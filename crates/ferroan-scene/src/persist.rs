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
//   Source/OpenSim.Data.SQLite/SQLiteSimulationData.cs
//     (StoreObject, RemoveObject, fillPrimRow, fillShapeRow, fillItemRow,
//      StorePrimInventory, StoreLandObject, fillLandRow)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (HasGroupChanged, isTimeToPersist, ProcessBackup)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (PeriodicBackup, UseBackup, the backup frame, Backup)
//   Source/OpenSim.Framework/LandData.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (CreateDefaultParcel)
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! SQLite, MySQL and PostgreSQL backup of one region's prims and its default parcel.
//!
//! [`persists`] and [`periodic_due`] decide which groups a backup includes.
//! The frame queues a [`BackupBatch`] and does not run SQL. [`save_groups`]
//! replaces each part's prim, shape and task-inventory rows by UUID, and
//! leaves a part that left the group. [`remove_group`] deletes one group.
//! [`store_default_parcel_if_absent`] writes the whole-region parcel when the
//! region has no land row, and no other land. [`store_land_object`] refills one
//! stored parcel's land row and rewrites its access rows the way
//! `StoreLandObject` does (Q648); the frame queues it for a stored edit of the
//! default parcel.
//!
//! The SQLite statements below are `SQLiteSimulationData.cs`'s. A MySQL pool
//! runs the same batch through [`crate::persist_mysql`], which ports
//! `MySQLSimulationData.cs`'s `REPLACE INTO` store paths, and a PostgreSQL pool
//! through [`crate::persist_pgsql`], which ports `PGSQLSimulationData.cs`'s
//! `UPDATE`-then-`INSERT` store paths (Q75b, the second half of P2.9b). The
//! dispatcher below picks the backend from the pool, and the three entry points
//! share the batch counts and the default parcel's fixture values.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ferroan_db::{Backend, Pool};
use ferroan_diag::{
    Kind, OBJECT_TASK_ITEMS, REGION_BACKUP_FRAMES, REGION_LAND_REMOVALS, REGION_LAND_STORES,
    REGION_LINKSET_PRIMS, REGION_OBJECTS, refuse,
};
use uuid::Uuid;

use crate::error::ObjectError;
use crate::objects::{
    InventoryItem, MAX_LINKSET_PRIMS, MAX_REGION_OBJECTS, MAX_TASK_ITEMS, ObjectGroup, ObjectPart,
};
use crate::parcels::Parcel;

/// `Scene.cs` `DEFAULT_MIN_TIME_FOR_PERSISTENCE`, in seconds.
pub const DEFAULT_MIN_SECONDS: i64 = 60;
/// `Scene.cs` `DEFAULT_MAX_TIME_FOR_PERSISTENCE`, in seconds.
pub const DEFAULT_MAX_SECONDS: i64 = 600;
/// One second in `DateTime` ticks. The scene multiplies the second counts by this.
pub const TICKS_PER_SECOND: i64 = 10_000_000;
/// One minute in `DateTime` ticks. `LandData.OtherCleanTime` counts minutes and
/// the autoreturn age is a tick difference, so the comparison scales one side.
pub const TICKS_PER_MINUTE: i64 = 60 * TICKS_PER_SECOND;
/// `Scene.cs` `m_update_backup`.
pub const DEFAULT_BACKUP_FRAMES: u64 = 200;
/// Largest accepted `UpdateStorageEveryNFrames`. Zero is refused because the frame test divides by it.
pub const MAX_BACKUP_FRAMES: u64 = 1_000_000;

pub(crate) const DEFAULT_PARCEL_FLAGS: u32 = 1 | 2 | 8 | 64 | (1 << 13) | (1 << 27) | (1 << 29);
pub(crate) const DEFAULT_PARCEL_AREA: i64 = 65_536;
pub(crate) const DEFAULT_BITMAP_LEN: usize = 512;
/// The fixture parcel's `LandData` constructor values, the set all three store
/// paths spell. SQLite writes them as literals inside its own statement; MySQL
/// and PostgreSQL bind them, so they live here once.
pub(crate) const DEFAULT_PARCEL_NAME: &str = "Your Parcel";
pub(crate) const DEFAULT_PARCEL_MEDIA_TYPE: &str = "none/none";
/// `LandData.cs` 66's field initialiser, `(byte)OpenMetaverse.LandingType.Direct`.
pub(crate) const DEFAULT_PARCEL_LANDING_TYPE: i64 = 2;

/// `[Startup] UseSceneBackup`, `PeriodicBackup` and the persistence window.
/// `PeriodicBackup` is the scene property, not an ini key. It starts true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupPolicy {
    pub use_backup: bool,
    pub periodic: bool,
    pub every_n_frames: u64,
    pub min_ticks: i64,
    pub max_ticks: i64,
}

impl Default for BackupPolicy {
    fn default() -> Self {
        Self {
            use_backup: true,
            periodic: true,
            every_n_frames: DEFAULT_BACKUP_FRAMES,
            min_ticks: DEFAULT_MIN_SECONDS * TICKS_PER_SECOND,
            max_ticks: DEFAULT_MAX_SECONDS * TICKS_PER_SECOND,
        }
    }
}

/// Groups to store and root uuids to remove. The frame builds this. A region
/// task writes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackupBatch {
    pub save: Vec<ObjectGroup>,
    pub delete: Vec<Uuid>,
}

/// One backup the region task writes, in queue order. `done` is the shutdown
/// ack. A periodic backup leaves it empty. `finish` tells the writer to exit
/// after this batch, while the circuit may still hold a sender. `land` is a
/// parcel store write (Q648, opened to every parcel by Q224) riding the same
/// channel: the writer runs it before the batch, and an edit queues it alone.
/// It stays **one store per message** though [`LandQueue::pending`] became a
/// list (Q224): the frame drains that list a store at a time, so a mutation that
/// stores two parcels still leaves the pin's two events as two messages.
/// `removals` are the `RemoveLandObject` calls (Q224) for parcels that left the
/// region's map in the same pass, and the writer runs **them before the store**:
/// that is `performFinalLandJoin`'s order (916 then 917), and a master's union
/// bitmap committed over slave rows still standing is the state the next load
/// reads back as the older slave. A removal list cannot coalesce the way a
/// store upsert does, so it is a list and not one slot, and
/// [`crate::parcels::ParcelMap`] — bounded by `region.parcels` — is what bounds
/// its length.
pub struct QueuedBackup {
    pub batch: BackupBatch,
    pub land: Option<StoredLand>,
    pub removals: Vec<Uuid>,
    pub done: Option<tokio::sync::oneshot::Sender<Result<(), String>>>,
    pub finish: bool,
}

/// One parcel's land-row store as `StoreLandObject` takes it (Q648): the stored
/// parcel with its edited fields, and the `Bitmap` column bytes its land row
/// arrived with. A generated default parcel has no row and no bytes; the writer
/// then stores the same 256 m whole-region bitmap
/// [`store_default_parcel_if_absent`] writes. The pin's `CreateDefaultParcel`
/// (LandManagementModule.cs 312-318) encodes the region's own cell grid, which
/// at 256 m — the only region size the config admits, the region refusing any
/// other `SizeX`/`SizeY` — is exactly this bitmap: every cell claimed, 512
/// bytes of `0xFF`.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredLand {
    pub parcel: Parcel,
    pub bitmap: Option<Vec<u8>>,
}

/// The `Backup(true)` answer (Q648): the batch the frame collected and the
/// parcel store writes that were still pending when the shutdown flush found
/// the writer's channel full. The region task puts each one on its own message
/// ahead of the batch: its blocking sends put the writes on the channel before
/// the finish message, and the writer exits on finish without ever seeing the
/// frame's pending list. When the flush had room the writes are already on the
/// channel ahead of the batch and `land` is empty. It is a list and not Q648's
/// one slot because a divide leaves two stores pending at once (Q224), and an
/// answer that carried one would drop the other on the one path whose whole
/// purpose is to lose nothing.
#[derive(Debug)]
pub struct ForcedBackupAnswer {
    pub batch: BackupBatch,
    pub land: Vec<StoredLand>,
    /// The removals still pending when the shutdown flush found the channel
    /// full (Q224), carried on that same message ahead of the finish message.
    pub removals: Vec<Uuid>,
}

/// The frame's pending land writes (Q648, extended by Q224). The frame holds a
/// bounded list of stores and a bounded removal list. The store list is **not**
/// a coalescing slot. Q648's single slot let the latest edit replace the pending
/// store, which is right for two edits of **one** parcel — a row upsert is
/// idempotent and the newer parcel already carries the older edit's fields — and
/// wrong for the two parcels one mutation stores. A divide stores the parent and
/// then the cut (`LandManagementModule.cs` 1313 then 1316), and under a full
/// channel the slot kept the cut's and dropped the parent's, so the parent's
/// whole-region row went on overlapping the cut's until the next load's
/// `ParcelMap::insert` dropped one of the two. `queue_land_write` now appends,
/// [`MAX_PENDING_LAND_STORES`] bounds the list and `land_stores_accepted`
/// refuses the excess through `region.land-stores`, and `flush_pending_land`
/// drains it a store at a time, front first, so the two leave as the pin's two
/// events do and in their order. A closed channel drops them once, with the
/// warning [`dropped_warned`] records, because no writer is left to take them.
/// The removal list is not coalesced either: a removal the writer never runs
/// leaves a `land` row the next load reads back as a parcel the region no longer
/// holds, so `queue_land_removals` refuses past [`MAX_LAND_REMOVALS`] and
/// reports it through `region.land-removals` instead of growing without bound.
/// C#'s `StoreLandObject` and `RemoveLandObject` are synchronous calls on the
/// edit's own thread; the frame runs no SQL (D39, Q74), so the writes trail the
/// edit by however long the writer takes. At shutdown the flush either puts the
/// writes on the channel ahead of the region's messages, or — channel full —
/// hands them back in the [`ForcedBackupAnswer`] the region carries before the
/// finish message.
#[derive(Debug, Default)]
pub struct LandQueue {
    pub pending: Vec<StoredLand>,
    pub removals: Vec<Uuid>,
    pub dropped_warned: bool,
}

/// [`LandQueue::removals`]' depth, the same 65,536 `region.parcels` puts on a
/// region's stored parcels: one pass removes no parcel the region does not hold.
pub const MAX_LAND_REMOVALS: u64 = 65_536;

/// How many of `count` removals a queue already holding `pending` accepts
/// (Q224). The excess is refused through `region.land-removals` with the
/// observed count, and the caller drops it: a removal the writer never runs
/// leaves a `land` row the next load reads back as a parcel the region no longer
/// holds. The pin places no bound here — `LandManagementModule.Clear`
/// (`LandManagementModule.cs` 874-897) collects every parcel's `GlobalID` and
/// fires `TriggerLandObjectRemoved` for each — so this is Ferroan's own, and the
/// region's parcel count is what makes it reachable.
pub fn land_removals_accepted(pending: usize, count: usize) -> usize {
    let pending = u64::try_from(pending).unwrap_or(u64::MAX);
    let incoming = u64::try_from(count).unwrap_or(u64::MAX);
    let room = MAX_LAND_REMOVALS.saturating_sub(pending);
    if incoming <= room {
        return count;
    }
    // The readout names the depth the list would have reached, not the depth of
    // the batch offered: the frame's two doors hand back what the channel
    // refused, so a batch can be one entry against a list already holding the
    // bound, and reporting the batch alone read `configured = 65536` beside
    // `observed = 1` (Q224's review NIT).
    let observed = pending.saturating_add(incoming);
    refuse(
        REGION_LAND_REMOVALS,
        Kind::Hard,
        MAX_LAND_REMOVALS,
        observed,
        "land removal",
    );
    usize::try_from(room).unwrap_or(0)
}

/// [`LandQueue::pending`]'s depth (Q224). One entry is one parcel's store write
/// waiting for the region task to run the pin's `StoreLandObject`. The pin holds
/// no such queue — its store is a synchronous call on the edit's own thread
/// (`Scene.cs` 953 wiring `OnLandObjectAdded` to `simDataService.StoreLandObject`)
/// — so the bound is Ferroan's, and it is small because the list only grows
/// while the writer's channel is full: that channel is four deep
/// (`backup_channel`), so 64 pending stores means 60 land edits queued behind a
/// writer that has taken no message. A divide is the only mutation that stores
/// two parcels at once, so the bound is 32 divides' worth, and each entry holds
/// one `Parcel` plus at most the 512-byte whole-region `Bitmap`. The excess is
/// refused through `region.land-stores` with the observed count and dropped, as
/// a refused removal is: the parcel's `land` row keeps the bytes it arrived
/// with, and a divide whose cut is refused leaves the region coming back
/// undivided rather than overlapping.
pub const MAX_PENDING_LAND_STORES: u64 = 64;

/// How many of `count` stores a queue already holding `pending` accepts (Q224),
/// the same shape as [`land_removals_accepted`] and for the same reason: the
/// excess is refused through `region.land-stores` with the observed count and
/// the caller drops it rather than growing the list without bound.
pub fn land_stores_accepted(pending: usize, count: usize) -> usize {
    let pending = u64::try_from(pending).unwrap_or(u64::MAX);
    let incoming = u64::try_from(count).unwrap_or(u64::MAX);
    let room = MAX_PENDING_LAND_STORES.saturating_sub(pending);
    if incoming <= room {
        return count;
    }
    // As [`land_removals_accepted`]: the depth the list would have reached. The
    // frame's store door always offers one, so reporting the offer alone put
    // `observed = 1` beside `configured = 64` (Q224's review NIT).
    let observed = pending.saturating_add(incoming);
    refuse(
        REGION_LAND_STORES,
        Kind::Hard,
        MAX_PENDING_LAND_STORES,
        observed,
        "land store",
    );
    usize::try_from(room).unwrap_or(0)
}

/// What [`crate::stored_scene::StoredScene::collect_backup`] selected.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparedBackup {
    pub batch: BackupBatch,
    pub full: Vec<u32>,
    pub roots: Vec<u32>,
}

/// The inputs of `ProcessBackup` and `isTimeToPersist`. Times are ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupFacts {
    pub backup: bool,
    pub deleted: bool,
    pub in_transit: bool,
    pub uuid_zero: bool,
    pub temporary: bool,
    pub selected: bool,
    pub attachment: bool,
    pub dirty: bool,
    pub use_backup: bool,
    pub forced: bool,
    pub shutting_down: bool,
    pub min_ticks: i64,
    pub max_ticks: i64,
    pub now: i64,
    pub last_changed: i64,
    pub first_changed: i64,
}

/// The parcel identity for one default-parcel write. The other fields are the
/// `LandData` constructor and `CreateDefaultParcel`'s 256 m bitmap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultParcel {
    pub id: Uuid,
    pub owner: Uuid,
    pub claim_date: i32,
    pub local_id: i32,
}

/// Frozen `DateTime.UtcNow.Ticks` for the column fixture. Pin9's `edit`
/// comparison assigns this one value to every part. A live backup reads the
/// clock inside each part copy (`SceneObjectPart.cs` 2475) and leaves the
/// live revision unchanged.
pub const BACKUP_COPY_TICKS: i64 = 6_380_000_000_000_740_200;

/// Low 32 bits, the same truncation as an unchecked C# `(int)` cast of a `long`.
pub fn backup_copy_crc(ticks: i64) -> i32 {
    ticks as i32
}

/// Assign one revision per part copy. Each call reads the clock, matching
/// `SceneObjectPart.Copy` (`SceneObjectPart.cs` 2475). The caller does not
/// write the revision back onto the live part.
pub fn stamp_backup_copy(group: &mut ObjectGroup, mut clock: impl FnMut() -> i64) {
    for part in &mut group.parts {
        part.pseudo_crc = Some(backup_copy_crc(clock()));
    }
}

/// `HasGroupChanged` scales the scene window by `2.0f` when the region has no
/// root agent. The multiply is a float multiply. An occupied region keeps the
/// scene ticks.
pub fn persist_window(min_ticks: i64, max_ticks: i64, empty_region: bool) -> (i64, i64) {
    if !empty_region {
        return (min_ticks, max_ticks);
    }
    let factor = 2.0f32;
    (
        (min_ticks as f32 * factor) as i64,
        (max_ticks as f32 * factor) as i64,
    )
}

/// `UpdateStorageEveryNFrames`. Zero and a value past [`MAX_BACKUP_FRAMES`] are refused.
pub fn backup_interval(configured: i64) -> Result<u64, ObjectError> {
    let observed = u64::try_from(configured).unwrap_or(0);
    if configured < 1 || observed > MAX_BACKUP_FRAMES {
        refuse(
            REGION_BACKUP_FRAMES,
            Kind::Hard,
            MAX_BACKUP_FRAMES,
            observed,
            "backup",
        );
        return Err(ObjectError::Store(format!(
            "backup interval {configured} is outside 1..={MAX_BACKUP_FRAMES}"
        )));
    }
    Ok(observed)
}

/// The frame counter has already moved. Due when periodic backup is on and the
/// frame divides the interval. An interval of zero is not due.
pub fn periodic_due(periodic_backup: bool, frame: u64, every_n_frames: u64) -> bool {
    periodic_backup && every_n_frames != 0 && frame.is_multiple_of(every_n_frames)
}

/// `ProcessBackup`'s decision to call `StoreObject`. A forced save still stores
/// a selected group and an attachment that is already marked for backup. It
/// does not store a temporary, deleted, in-transit or zero-uuid group, a group
/// that is not marked for backup, a clean group, or any group when backup is
/// off. An attachment is never marked for backup in practice: the seat's
/// `DetachFromBackup` (`AttachmentsModule.cs` 709) clears the flag before
/// `ProcessBackup`'s `!Backup` return (`SceneObjectGroup.cs` 3224–3229), so
/// the builder reads the registry and a forced save never stores a worn group
/// (Q571a).
pub fn persists(facts: &BackupFacts) -> bool {
    if !facts.backup || facts.deleted || facts.in_transit || facts.uuid_zero || facts.temporary {
        return false;
    }
    if !facts.dirty || !facts.use_backup {
        return false;
    }
    facts.forced || time_to_persist(facts)
}

fn time_to_persist(facts: &BackupFacts) -> bool {
    if facts.selected || facts.deleted || facts.attachment || !facts.dirty {
        return false;
    }
    if facts.shutting_down {
        return true;
    }
    let (min_ticks, max_ticks) = if facts.min_ticks == 0 || facts.max_ticks == 0 {
        (
            DEFAULT_MIN_SECONDS * TICKS_PER_SECOND,
            DEFAULT_MAX_SECONDS * TICKS_PER_SECOND,
        )
    } else {
        (facts.min_ticks, facts.max_ticks)
    };
    let last = if facts.last_changed == 0 {
        facts.now
    } else {
        facts.last_changed
    };
    let first = if facts.first_changed == 0 {
        facts.now
    } else {
        facts.first_changed
    };
    facts.now.saturating_sub(last) > min_ticks || facts.now.saturating_sub(first) > max_ticks
}

/// The inputs of `ProcessBackup`'s autoreturn block, one root's worth. The
/// frame's sweep ([`crate::TerrainFrame`]'s backup pass) builds these from the
/// parcel under the root's position, the root's own fields and the sitter walk,
/// and the preamble guards it drops before them are the block's own first
/// four returns: the `Backup` flag (an attachment is never subscribed, so its
/// `ProcessBackup` never runs), `IsDeleted`, `inTransit` and `UUID.IsZero()`
/// (`SceneObjectGroup.cs` 3224-3240 at Pin10), then `TemporaryOnRez` (3238).
/// The three scene gates ahead of the block (3246-3248: `!ShuttingDown`,
/// `LoginsEnabled`, `!LoadingPrims`) have no Ferroan state here, and two of
/// them hold structurally: the periodic backup pass runs only in the frame
/// loop, after the region's prims are admitted (`!LoadingPrims`) and before
/// the shutdown batch (`!ShuttingDown`, which the shutdown pass never sweeps).
/// `LoginsEnabled` is the third, and the pin does not hold it on every frame
/// either: it turns logins on at frame 20 (`Scene.cs` 1896-1909), after the
/// heartbeat's backup gate at 1880, so a configured backup interval of 1 to 19
/// frames sweeps a couple of seconds before the pin does. The set is the same
/// once the region is open — the enable changes nothing this block reads — and
/// the shipped default interval is 200 frames, whose first pass falls after the
/// enable (Q707's review).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoreturnFacts {
    /// `parcel.LandData.OtherCleanTime` — the autoreturn number of minutes
    /// (`LandData.cs` 710-724). Zero turns the block off (3253-3254); the pin
    /// reads the stored value with no range test, so a negative one is not a
    /// second off switch.
    pub other_clean_time: i32,
    /// `parcel.LandData.OwnerID` (3256).
    pub parcel_owner: Uuid,
    /// `parcel.LandData.GroupID` (3257-3258).
    pub parcel_group: Uuid,
    /// `SceneObjectGroup.OwnerID`, the root part's (3256).
    pub owner: Uuid,
    /// `SceneObjectGroup.GroupID`, the root part's (3257).
    pub group: Uuid,
    /// `DateTime.UtcNow` minus `RootPart.Rezzed`, in `DateTime` ticks (3260).
    /// A future `Rezzed` reads negative, as the pin's `TimeSpan` does.
    pub age_ticks: i64,
    /// A live non-NPC avatar sitting on the group: the pin's sitter loop
    /// (3266-3275) answers true when any of the group's sitting avatars is
    /// `!IsDeleted && !IsNPC && IsSatOnObject`, and one that answers keeps the
    /// group. `IsDeleted` is the presence's removal in Ferroan — a logout drops
    /// the presence and its seat with it — and an NPC sitter does not keep.
    pub sitter: bool,
}

/// `ProcessBackup`'s autoreturn decision (`SceneObjectGroup.cs` 3246-3285 at
/// Pin10, 3186-3224 at Pin9 — the block is byte-identical at both pins), the
/// eligibility half of the backup pass (P5.8b, Q707).
///
/// The object stays when its owner matches the parcel's, when its group matches
/// a non-zero parcel group, or when the parcel's `OtherCleanTime` is 0 (3253-
/// 3258). A zero parcel group is the escape the pin's disjunct keeps: with no
/// group on the land, every stranger's object is eligible whatever group it
/// carries, its own included. Past the age — `(UtcNow - Rezzed).TotalMinutes`
/// strictly greater than `OtherCleanTime` (3260-3261) — a live non-NPC sitter
/// keeps the group and an NPC sitter does not (3266-3275).
///
/// The age comparison is the pin's in integers: `TotalMinutes` is the tick
/// difference over 10^7 as a double, and `age_ticks > other_clean_time *
/// TICKS_PER_MINUTE` is that comparison's exact form for the minute counts a
/// parcel carries — the division's rounding cannot move a difference of one
/// tick (10^-7 minutes) across an integral bound while the bound is an
/// ordinary minute count. The equal age stays, as `>` does.
///
/// It is not exact at the field's extremes (Q707's review, measured over the
/// first 399 ticks past each bound): at `OtherCleanTime` 2147483647 and
/// -2147483648 the pin's double rounds back onto the bound one tick past it and
/// stays, where the integer comparison leaves; `OtherCleanTime` 1073741823, the
/// third value the review named, agrees at every tick of that range, its
/// exponent's unit in the last place (2^-23 minutes) still resolving 10^-7.
/// None of the three is a viewer's ordinary parcel setting, and the unit tests
/// pin the just-before and just-after cases at ordinary counts.
pub fn autoreturn_eligible(facts: &AutoreturnFacts) -> bool {
    if facts.other_clean_time == 0 {
        return false;
    }
    if facts.parcel_owner == facts.owner {
        return false;
    }
    if facts.parcel_group == facts.group && !facts.parcel_group.is_nil() {
        return false;
    }
    let bound = i64::from(facts.other_clean_time) * TICKS_PER_MINUTE;
    if facts.age_ticks <= bound {
        return false;
    }
    !facts.sitter
}

/// Replace each part's prim, shape and task-inventory rows. `parts[0]` is the
/// root, and its uuid is the scene group id. Each part is deleted by UUID
/// before it is inserted, which is how a linked part leaves its old
/// `SceneGroupID`. A part that left the group stays until [`remove_group`].
///
/// On MySQL the same batch runs as [`crate::persist_mysql`]'s `REPLACE INTO`
/// of `MySQLSimulationData.StoreObject` plus each part's
/// `StorePrimInventory` replacement, in one transaction (D72's write rule). On
/// PostgreSQL it runs as [`crate::persist_pgsql`]'s `UPDATE`-then-`INSERT`
/// pair per part of `PGSQLSimulationData.StoreObject`, in one transaction.
pub async fn save_groups(
    pool: &Pool,
    region: Uuid,
    groups: &[ObjectGroup],
) -> Result<(), ObjectError> {
    check_counts(groups)?;
    if pool.mysql().is_some() {
        return crate::persist_mysql::save_groups(pool, region, groups).await;
    }
    if pool.postgres().is_some() {
        return crate::persist_pgsql::save_groups(pool, region, groups).await;
    }
    let Some(sqlite) = pool.sqlite() else {
        return Err(ObjectError::Store(
            "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
        ));
    };
    let mut tx = sqlite.begin().await.map_err(store)?;
    save_groups_in(&mut tx, region, groups).await?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// [`save_groups`]'s writes over a transaction the caller opens and commits.
///
/// The split exists for [`write_backup_batch`], which runs a batch's saves and
/// removes in one transaction. The counts are not checked here: [`save_groups`]
/// checks them for its own batch and [`write_backup_batch`] checks them for
/// its, before either opens a transaction.
async fn save_groups_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    region: Uuid,
    groups: &[ObjectGroup],
) -> Result<(), ObjectError> {
    let region_text = uuid_text(region);
    for group in groups {
        let Some(root) = group.parts.first() else {
            continue;
        };
        let group_id = uuid_text(root.uuid);
        for part in &group.parts {
            delete_part(tx, &uuid_text(part.uuid)).await?;
        }
        for (index, part) in group.parts.iter().enumerate() {
            let start = if index == 0 {
                group.rez_parameter.as_deref()
            } else {
                None
            };
            insert_prim(tx, part, &group_id, &region_text, start).await?;
            insert_shape(tx, part).await?;
            for item in &part.items {
                insert_item(tx, part, item).await?;
            }
        }
    }
    Ok(())
}

/// `RemoveObject`. The group's prims, shapes and task items are deleted. Land is left in place.
///
/// On MySQL the three deletes run as [`crate::persist_mysql`]'s subquery
/// triple, which reaches the same rows as the pin's collect-then-`IN`
/// sequence and needs no region predicate, as `MySQLSimulationData.RemoveObject`
/// itself has none. On PostgreSQL the three deletes are
/// [`crate::persist_pgsql`]'s, in `PGSQLSimulationData.RemoveObject`'s own
/// order and with the same absence of a region predicate.
pub async fn remove_group(pool: &Pool, region: Uuid, group: Uuid) -> Result<(), ObjectError> {
    if pool.mysql().is_some() {
        return crate::persist_mysql::remove_group(pool, group).await;
    }
    if pool.postgres().is_some() {
        return crate::persist_pgsql::remove_group(pool, group).await;
    }
    let Some(sqlite) = pool.sqlite() else {
        return Err(ObjectError::Store(
            "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
        ));
    };
    let mut tx = sqlite.begin().await.map_err(store)?;
    delete_group(&mut tx, &uuid_text(group), &uuid_text(region)).await?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// One prim backup batch as one transaction: every group's rows replaced and
/// every removed group's rows deleted, or none of them.
///
/// [`save_groups`] and [`remove_group`] each commit their own transaction, so a
/// writer stopped between them leaves the saves committed and the deletes rolled
/// back or never started — a batch half written, with the store holding edited
/// rows for a group the region no longer has and holding the removed group's
/// rows as though it still did. That is not a hypothetical stopping point: the
/// region's backup writer is aborted whenever a runtime stop's `save-join` wait
/// is cut short or its caller is abandoned inside it
/// (`crates/ferroan-region/src/region_stop.rs`), because dropping a `JoinHandle`
/// detaches the task behind it and the writer would go on holding the region's
/// object store with nothing able to observe or stop it. The abort lands at the
/// writer's next await point, which is inside whichever call is running.
///
/// So the batch is one transaction on all three backends, and an abort rolls the
/// whole batch back instead of splitting it. D72's write rule is one transaction
/// per store call; this is the one caller whose call *is* the batch. The counts
/// are checked here as [`save_groups`] checks them, before any row is written,
/// so a batch over a linkset or task-item bound refuses without opening a
/// transaction.
pub async fn write_backup_batch(
    pool: &Pool,
    region: Uuid,
    batch: &BackupBatch,
) -> Result<(), ObjectError> {
    check_counts(&batch.save)?;
    if batch.save.is_empty() && batch.delete.is_empty() {
        return Ok(());
    }
    // The dispatch matches [`Backend`] with no wildcard arm, for the reason
    // `writes_object_backup`'s match states beside it: a backend the region
    // claims to write and that has no arm here drops that region's batches while
    // every test that can run stays green. That is not hypothetical. This
    // function's first cut had a MySQL arm and a SQLite arm, written before Q75b
    // taught `save_groups` and `remove_group` a PostgreSQL one, and the merge
    // that brought Q75b in left `writes_object_backup` answering true for
    // `ObjectStoreKind::Postgres` while this function refused every batch —
    // quietly, because the writer logs the refusal and a runtime stop seals
    // itself `Stopped` either way. An exhaustive match would not have compiled
    // until the third arm was written, so a fourth backend fails the build the
    // same way until its policy is stated here.
    //
    // Each arm's `let Some` is unreachable: the arm is chosen by `pool.backend()`
    // and the three accessors answer for the same `Inner` that field records.
    // The fallback stays so the function answers an error rather than panicking
    // if the two ever disagree.
    match pool.backend() {
        Backend::Sqlite => {
            let Some(sqlite) = pool.sqlite() else {
                return Err(ObjectError::Store("connection is not SQLite".to_owned()));
            };
            let mut tx = sqlite.begin().await.map_err(store)?;
            save_groups_in(&mut tx, region, &batch.save).await?;
            let region_text = uuid_text(region);
            for group in &batch.delete {
                delete_group(&mut tx, &uuid_text(*group), &region_text).await?;
            }
            tx.commit().await.map_err(store)?;
        }
        Backend::Mysql => {
            let Some(mysql) = pool.mysql() else {
                return Err(ObjectError::Store("connection is not MySQL".to_owned()));
            };
            let mut tx = mysql.begin().await.map_err(store)?;
            crate::persist_mysql::save_groups_in(&mut tx, region, &batch.save).await?;
            for group in &batch.delete {
                crate::persist_mysql::remove_group_in(&mut tx, *group).await?;
            }
            tx.commit().await.map_err(store)?;
        }
        Backend::Postgres => {
            let Some(postgres) = pool.postgres() else {
                return Err(ObjectError::Store(
                    "connection is not PostgreSQL".to_owned(),
                ));
            };
            let mut tx = postgres.begin().await.map_err(store)?;
            crate::persist_pgsql::save_groups_in(&mut tx, region, &batch.save).await?;
            for group in &batch.delete {
                crate::persist_pgsql::remove_group_in(&mut tx, *group).await?;
            }
            tx.commit().await.map_err(store)?;
        }
    }
    Ok(())
}

/// `StoreLandObject` for the default whole-region parcel, and only when this
/// region has no land row. A second call does not write another parcel, and
/// this path writes no access row. The bitmap is the 256 m square.
///
/// On MySQL the row is [`crate::persist_mysql`]'s `REPLACE INTO land` of
/// `MySQLSimulationData.StoreLandObject` with the same fixture values, and on
/// PostgreSQL it is [`crate::persist_pgsql`]'s `RemoveLandObject`-then-`INSERT`
/// of `PGSQLSimulationData.StoreLandObject` with the same values. The
/// access-list half of `StoreLandObject` stays unwritten here on all three
/// backends; non-default parcels and their access lists are P2.0e4.w1.
pub async fn store_default_parcel_if_absent(
    pool: &Pool,
    region: Uuid,
    parcel: &DefaultParcel,
) -> Result<(), ObjectError> {
    if pool.mysql().is_some() {
        return crate::persist_mysql::store_default_parcel_if_absent(pool, region, parcel).await;
    }
    if pool.postgres().is_some() {
        return crate::persist_pgsql::store_default_parcel_if_absent(pool, region, parcel).await;
    }
    let Some(sqlite) = pool.sqlite() else {
        return Err(ObjectError::Store(
            "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
        ));
    };
    let region_text = uuid_text(region);
    let mut tx = sqlite.begin().await.map_err(store)?;
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM land WHERE RegionUUID = ?1 COLLATE NOCASE")
            .bind(&region_text)
            .fetch_one(&mut *tx)
            .await
            .map_err(store)?;
    if count == 0 {
        insert_default_parcel(&mut tx, &region_text, parcel).await?;
    }
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// `StoreLandObject` for one stored parcel — the default whole-region parcel or
/// any other (Q224) — and the write an edit reaches through the pin's event
/// chain: `LandObject.UpdateLandProperties` ends at
/// `m_scene.LandChannel.UpdateLandObject` (LandObject.cs 719),
/// `LandManagementModule.UpdateLandObject` (252-275) fires
/// `TriggerLandObjectUpdated`, which fires `TriggerLandObjectAdded`
/// (EventManager.cs 2057-2060), and `Scene.cs` 953 wires that to
/// `simDataService.StoreLandObject`.
///
/// The `land` row is one upsert on its `UUID` primary key — the pin's
/// `Rows.Find(GlobalID)` answers the same row — refilled column for column as
/// `fillLandRow` (2439-2508) fills it, and the parcel's access rows are deleted
/// and re-added from the stored list in first-occurrence order, exact
/// `(agent, flags)` duplicates dropped as the pin's `HashSet` drops them
/// (1103-1119). One transaction, as the pin's single `Commit()` is. The UUID
/// match is the primary key's, exact and case-sensitive as the pin's ordinal
/// `ToString()` comparison is; both servers write lower-case hyphenated UUIDs.
///
/// `Dwell` follows the pin's float-into-Int32-column assignment (the schema
/// column is `INTEGER`, LandData.cs 117 is a float): .NET converts with
/// banker's rounding, so `round_ties_even` matches. A value that arrives from
/// the store is always integral, and no parcel edit on this row's paths moves
/// it (the UDP args carry none; `SetParcelOtherCleanTime` stores the clean
/// time), so the rounding is only ever exact.
///
/// **The three backends do not do the same thing, and this port follows each.**
/// MySQL runs `MySQLSimulationData.StoreLandObject` (779-837): a
/// `REPLACE INTO land` of `FillLandCommand`'s 44 values, then the access delete,
/// then one insert per entry of a **four**-column list that carries `Expires`,
/// with **no** deduplication. PostgreSQL runs `PGSQLSimulationData.StoreLandObject`
/// (819-863): `RemoveLandObject` first, then its `INSERT INTO land` with
/// `CreateLandParameters`' 45 values on one connection, then one
/// `INSERT INTO landaccesslist` per entry — also four columns, also no dedup —
/// on a second. SQLite is the only one of the three whose `landaccesslist` has
/// no `Expires` column at all (`RegionStore.migrations` 195-198: `LandUUID`,
/// `AccessUUID`, `Flags string`), the only one that deduplicates, and the only
/// one whose load reads the column back as zero (`buildLandAccessData` 2195-2202
/// assigns `entry.Expires = 0`). [`crate::persist_mysql`] and
/// [`crate::persist_pgsql`] carry those two arms.
///
/// **The list survives a round trip on all three, and what each one loses is a
/// different thing** (Q224's review NIT, which found this paragraph claiming the
/// opposite for SQLite). The SQLite arm below inserts the entries, so they come
/// back; what does not is `Expires`, for which its schema has no column and whose
/// load reads zero. On PostgreSQL the pin stores **no** list at all:
/// `CreateLandAccessParameters` types the `AccessList` enum as `Varchar`, Npgsql
/// refuses it, and the throw lands after the `land` insert has committed on its
/// own connection —
/// [TB98](../../../docs/tranquillity-bugs/tb98-a-postgres-parcel-access.md). This
/// branch binds the flags as an integer and so stores what the pin cannot, which
/// is the recorded departure rather than a reproduction of it, and the oracle
/// compares the pin's empty list. MySQL is the one of the three that reproduces
/// the pin exactly, list and `Expires` both.
pub async fn store_land_object(
    pool: &Pool,
    region: Uuid,
    land: &StoredLand,
) -> Result<(), ObjectError> {
    if pool.mysql().is_some() {
        return crate::persist_mysql::store_land_object(pool, region, land).await;
    }
    if pool.postgres().is_some() {
        return crate::persist_pgsql::store_land_object(pool, region, land).await;
    }
    let Some(sqlite) = pool.sqlite() else {
        return Err(ObjectError::Store(
            "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
        ));
    };
    let parcel = &land.parcel;
    let region_text = uuid_text(region);
    let bitmap = land
        .bitmap
        .clone()
        .unwrap_or_else(|| vec![0xff_u8; DEFAULT_BITMAP_LEN]);
    let mut tx = sqlite.begin().await.map_err(store)?;
    sqlx::query(LAND_UPSERT)
        .bind(uuid_text(parcel.id))
        .bind(&region_text)
        .bind(i64::from(parcel.local_id))
        .bind(&bitmap)
        .bind(&parcel.name)
        .bind(&parcel.description)
        .bind(uuid_text(parcel.owner))
        .bind(if parcel.group_owned { "True" } else { "False" })
        .bind(i64::from(parcel.area))
        .bind(i64::from(parcel.auction))
        .bind(i64::from(parcel.category))
        .bind(i64::from(parcel.claim_date))
        .bind(i64::from(parcel.claim_price))
        .bind(uuid_text(parcel.group))
        .bind(i64::from(parcel.sale_price))
        .bind(i64::from(parcel.status))
        .bind(i64::from(parcel.flags))
        .bind(i64::from(parcel.landing_type))
        .bind(i64::from(parcel.media_auto_scale))
        .bind(uuid_text(parcel.media_id))
        .bind(&parcel.media_url)
        .bind(&*parcel.music_url)
        .bind(f64::from(parcel.pass_hours))
        .bind(i64::from(parcel.pass_price))
        .bind(uuid_text(parcel.snapshot))
        .bind(f64::from(parcel.location[0]))
        .bind(f64::from(parcel.location[1]))
        .bind(f64::from(parcel.location[2]))
        .bind(f64::from(parcel.look_at[0]))
        .bind(f64::from(parcel.look_at[1]))
        .bind(f64::from(parcel.look_at[2]))
        .bind(uuid_text(parcel.auth_buyer))
        .bind(i64::from(parcel.other_clean_time))
        // The rounded float always holds an integral value from the store's
        // INTEGER column here, so the saturating cast cannot move it.
        .bind(parcel.dwell.round_ties_even() as i64)
        .bind(&parcel.media_type)
        .bind(&parcel.media_description)
        .bind(format!("{},{}", parcel.media_size[0], parcel.media_size[1]))
        .bind(bit(parcel.media_loop))
        .bind(bit(parcel.obscure_music))
        .bind(bit(parcel.obscure_media))
        .bind(bit(parcel.see_avs))
        .bind(bit(parcel.any_av_sounds))
        .bind(bit(parcel.group_av_sounds))
        .bind(parcel.environment.as_deref().unwrap_or(""))
        .execute(&mut *tx)
        .await
        .map_err(store)?;
    sqlx::query("DELETE FROM landaccesslist WHERE LandUUID = ?1")
        .bind(uuid_text(parcel.id))
        .execute(&mut *tx)
        .await
        .map_err(store)?;
    let mut stored = std::collections::HashSet::new();
    for entry in &parcel.access {
        if !stored.insert((entry.agent, entry.flags)) {
            continue;
        }
        sqlx::query("INSERT INTO landaccesslist (LandUUID, AccessUUID, Flags) VALUES (?1, ?2, ?3)")
            .bind(uuid_text(parcel.id))
            .bind(uuid_text(entry.agent))
            .bind(i64::from(entry.flags))
            .execute(&mut *tx)
            .await
            .map_err(store)?;
    }
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// `RemoveLandObject` for one parcel (Q224), the call `Scene.cs` 954 wires to
/// `EventManager.OnLandObjectRemoved` and `LandManagementModule` fires from
/// `removeLandObject` (866) and from `Clear` (894) for every old parcel.
///
/// **The three backends differ, and this port follows each.** SQLite
/// (`SQLiteSimulationData.cs` 1029-1067) deletes the `land` row by primary key
/// and then every `landaccesslist` row whose `LandUUID` matches, in one
/// `Commit()` whose adapter updates run `landDa` before `landAccessListDa`.
/// PostgreSQL (`PGSQLSimulationData.cs` 869-887) deletes the same two, on two
/// separate connections with no transaction. **MySQL
/// (`MySQLSimulationData.cs` 759-777) deletes the `land` row only** — it has no
/// access delete at all, so a removed parcel's access rows stay behind as
/// orphans on that backend and on no other. [`crate::persist_mysql`] carries
/// that arm and the difference is recorded there and in
/// [docs/found/Q224.md](../../../docs/found/Q224.md).
///
/// The orphan state is loadable on all three: every backend's
/// `LoadLandObjects` selects the region's `land` rows first and reads access
/// rows only for a parcel that is there (`SQLiteSimulationData.cs` 1132-1156,
/// `MySQLSimulationData.cs` 1008-1053, `PGSQLSimulationData.cs` 771-813), so a
/// standing access row is never read and the next `StoreLandObject` for that
/// parcel deletes it. Ferroan still wraps each backend's deletes in one
/// transaction, where the pin's are atomic on none of the three; the divergence
/// and the reason for it are
/// [D-Q224-the-parcel-write-is-one-transaction](../../../docs/decisions/D-Q224-the-parcel-write-is-one-transaction.md).
pub async fn remove_land_object(pool: &Pool, parcel: Uuid) -> Result<(), ObjectError> {
    if pool.mysql().is_some() {
        return crate::persist_mysql::remove_land_object(pool, parcel).await;
    }
    if pool.postgres().is_some() {
        return crate::persist_pgsql::remove_land_object(pool, parcel).await;
    }
    let Some(sqlite) = pool.sqlite() else {
        return Err(ObjectError::Store(
            "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
        ));
    };
    let parcel_text = uuid_text(parcel);
    let mut tx = sqlite.begin().await.map_err(store)?;
    // `Commit()` updates `landDa` before `landAccessListDa` (1170-1173), so the
    // land row goes first here too.
    sqlx::query("DELETE FROM land WHERE UUID = ?1")
        .bind(&parcel_text)
        .execute(&mut *tx)
        .await
        .map_err(store)?;
    sqlx::query("DELETE FROM landaccesslist WHERE LandUUID = ?1")
        .bind(&parcel_text)
        .execute(&mut *tx)
        .await
        .map_err(store)?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// The `fillLandRow` column list (2439-2508) as one upsert: insert the row when
/// the file holds none for the parcel's `UUID`, refill every column when it
/// holds one. The column order is the port of `fillLandRow`'s assignment order.
const LAND_UPSERT: &str = "INSERT INTO land (
            UUID, RegionUUID, LocalLandID, Bitmap, Name, Desc, OwnerUUID, IsGroupOwned, Area,
            AuctionID, Category, ClaimDate, ClaimPrice, GroupUUID, SalePrice, LandStatus, LandFlags,
            LandingType, MediaAutoScale, MediaTextureUUID, MediaURL, MusicURL, PassHours, PassPrice,
            SnapshotUUID, UserLocationX, UserLocationY, UserLocationZ, UserLookAtX, UserLookAtY,
            UserLookAtZ, AuthbuyerID, OtherCleanTime, Dwell, MediaType, MediaDescription, MediaSize,
            MediaLoop, ObscureMusic, ObscureMedia, SeeAVs, AnyAVSounds, GroupAVSounds, environment
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
            ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34,
            ?35, ?36, ?37, ?38, ?39, ?40, ?41, ?42, ?43, ?44
        )
        ON CONFLICT(UUID) DO UPDATE SET
            RegionUUID = excluded.RegionUUID,
            LocalLandID = excluded.LocalLandID,
            Bitmap = excluded.Bitmap,
            Name = excluded.Name,
            Desc = excluded.Desc,
            OwnerUUID = excluded.OwnerUUID,
            IsGroupOwned = excluded.IsGroupOwned,
            Area = excluded.Area,
            AuctionID = excluded.AuctionID,
            Category = excluded.Category,
            ClaimDate = excluded.ClaimDate,
            ClaimPrice = excluded.ClaimPrice,
            GroupUUID = excluded.GroupUUID,
            SalePrice = excluded.SalePrice,
            LandStatus = excluded.LandStatus,
            LandFlags = excluded.LandFlags,
            LandingType = excluded.LandingType,
            MediaAutoScale = excluded.MediaAutoScale,
            MediaTextureUUID = excluded.MediaTextureUUID,
            MediaURL = excluded.MediaURL,
            MusicURL = excluded.MusicURL,
            PassHours = excluded.PassHours,
            PassPrice = excluded.PassPrice,
            SnapshotUUID = excluded.SnapshotUUID,
            UserLocationX = excluded.UserLocationX,
            UserLocationY = excluded.UserLocationY,
            UserLocationZ = excluded.UserLocationZ,
            UserLookAtX = excluded.UserLookAtX,
            UserLookAtY = excluded.UserLookAtY,
            UserLookAtZ = excluded.UserLookAtZ,
            AuthbuyerID = excluded.AuthbuyerID,
            OtherCleanTime = excluded.OtherCleanTime,
            Dwell = excluded.Dwell,
            MediaType = excluded.MediaType,
            MediaDescription = excluded.MediaDescription,
            MediaSize = excluded.MediaSize,
            MediaLoop = excluded.MediaLoop,
            ObscureMusic = excluded.ObscureMusic,
            ObscureMedia = excluded.ObscureMedia,
            SeeAVs = excluded.SeeAVs,
            AnyAVSounds = excluded.AnyAVSounds,
            GroupAVSounds = excluded.GroupAVSounds,
            environment = excluded.environment";

pub(crate) fn check_counts(groups: &[ObjectGroup]) -> Result<(), ObjectError> {
    let mut prims = 0u64;
    for group in groups {
        let count = group.parts.len() as u64;
        prims = prims.saturating_add(count);
        if count > MAX_LINKSET_PRIMS {
            refuse(
                REGION_LINKSET_PRIMS,
                Kind::Hard,
                MAX_LINKSET_PRIMS,
                count,
                "backup",
            );
            return Err(ObjectError::Linkset {
                configured: MAX_LINKSET_PRIMS,
                observed: count,
            });
        }
        for part in &group.parts {
            let items = part.items.len() as u64;
            if items > MAX_TASK_ITEMS {
                refuse(
                    OBJECT_TASK_ITEMS,
                    Kind::Hard,
                    MAX_TASK_ITEMS,
                    items,
                    "backup",
                );
                return Err(ObjectError::TaskItems {
                    configured: MAX_TASK_ITEMS,
                    observed: items,
                });
            }
        }
    }
    if prims > MAX_REGION_OBJECTS {
        refuse(
            REGION_OBJECTS,
            Kind::Hard,
            MAX_REGION_OBJECTS,
            prims,
            "backup",
        );
        return Err(ObjectError::Objects {
            configured: MAX_REGION_OBJECTS,
            observed: prims,
        });
    }
    Ok(())
}

async fn delete_group(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    group: &str,
    region: &str,
) -> Result<(), ObjectError> {
    sqlx::query(
        "DELETE FROM primitems WHERE primID IN (SELECT UUID FROM prims WHERE SceneGroupID = ?1 AND RegionUUID = ?2)",
    )
    .bind(group)
    .bind(region)
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    sqlx::query(
        "DELETE FROM primshapes WHERE UUID IN (SELECT UUID FROM prims WHERE SceneGroupID = ?1 AND RegionUUID = ?2)",
    )
    .bind(group)
    .bind(region)
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    sqlx::query("DELETE FROM prims WHERE SceneGroupID = ?1 AND RegionUUID = ?2")
        .bind(group)
        .bind(region)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

/// `StoreObject` finds a part by UUID. Task items for that part are replaced,
/// matching `StorePrimInventory`.
async fn delete_part(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    uuid: &str,
) -> Result<(), ObjectError> {
    sqlx::query("DELETE FROM primitems WHERE primID = ?1")
        .bind(uuid)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    sqlx::query("DELETE FROM primshapes WHERE UUID = ?1")
        .bind(uuid)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    sqlx::query("DELETE FROM prims WHERE UUID = ?1")
        .bind(uuid)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

async fn insert_prim(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    part: &ObjectPart,
    group: &str,
    region: &str,
    start: Option<&str>,
) -> Result<(), ObjectError> {
    let (sound, gain) = if part.sound.is_nil() {
        (uuid_text(Uuid::nil()), 0.0)
    } else {
        (uuid_text(part.sound), part.sound_gain)
    };
    let keyframe = part.raw.keyframe_motion.clone().unwrap_or_default();
    // `SerializeAnimations` (`SceneObjectPart.cs` 6118-6150 at Pin10): the
    // part's live animation list in the blob's own format — null for the
    // part that never had one (`AnimationsNames == null`), `{0}` for the
    // emptied one. The load-time blob (`part.raw.sopanims`) would write what
    // the store loaded, not what a script has since started or stopped; the
    // live list is what the pin's backup binds, as `insert_shape` binds the
    // live scale, and the materialized enumeration order is the order the
    // serializer walks (Q477, docs/found/Q477.md).
    let animations = part.animations.as_deref().map(crate::xml::animation_bytes);
    let vehicle = part
        .raw
        .vehicle
        .clone()
        .filter(|text| !text.is_empty())
        .unwrap_or_default();
    let inertia = part
        .raw
        .phys_inertia
        .clone()
        .filter(|text| !text.is_empty())
        .unwrap_or_default();
    sqlx::query(
        "INSERT INTO prims (
            UUID, RegionUUID, CreationDate, Name, LinkNumber, SceneGroupID, Text, Description,
            SitName, TouchName, ObjectFlags, CreatorID, OwnerID, GroupID, LastOwnerID, RezzerID,
            OwnerMask, NextOwnerMask, GroupMask, EveryoneMask, BaseMask,
            PositionX, PositionY, PositionZ, GroupPositionX, GroupPositionY, GroupPositionZ,
            VelocityX, VelocityY, VelocityZ, AngularVelocityX, AngularVelocityY, AngularVelocityZ,
            AccelerationX, AccelerationY, AccelerationZ, RotationX, RotationY, RotationZ, RotationW,
            SitTargetOffsetX, SitTargetOffsetY, SitTargetOffsetZ,
            SitTargetOrientW, SitTargetOrientX, SitTargetOrientY, SitTargetOrientZ, SitTargetActive,
            standtargetx, standtargety, standtargetz, sitactrange,
            ColorR, ColorG, ColorB, ColorA, PayPrice, PayButton1, PayButton2, PayButton3, PayButton4,
            TextureAnimation, ParticleSystem,
            CameraEyeOffsetX, CameraEyeOffsetY, CameraEyeOffsetZ,
            CameraAtOffsetX, CameraAtOffsetY, CameraAtOffsetZ,
            LoopedSound, LoopedSoundGain, ForceMouselook, ScriptAccessPin, AllowedDrop, DieAtEdge,
            SalePrice, SaleType, ClickAction, Material, CollisionSound, CollisionSoundVolume,
            VolumeDetect, MediaURL, AttachedPosX, AttachedPosY, AttachedPosZ, DynAttrs,
            PhysicsShapeType, Density, GravityModifier, Friction, Restitution, KeyframeMotion,
            PassTouches, PassCollisions, RotationAxisLocks, Vehicle, PhysInertia, pseudocrc,
            sopanims, linksetdata, StartStr
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
            ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32,
            ?33, ?34, ?35, ?36, ?37, ?38, ?39, ?40, ?41, ?42, ?43, ?44, ?45, ?46, ?47, ?48,
            ?49, ?50, ?51, ?52, ?53, ?54, ?55, ?56, ?57, ?58, ?59, ?60, ?61, ?62, ?63, ?64,
            ?65, ?66, ?67, ?68, ?69, ?70, ?71, ?72, ?73, ?74, ?75, ?76, ?77, ?78, ?79, ?80,
            ?81, ?82, ?83, ?84, ?85, ?86, ?87, ?88, ?89, ?90, ?91, ?92, ?93, ?94, ?95, ?96,
            ?97, ?98, ?99, ?100, ?101, ?102
        )",
    )
    .bind(uuid_text(part.uuid))
    .bind(region)
    .bind(i64::from(part.creation_date))
    .bind(&part.name)
    .bind(i64::from(part.link_num))
    .bind(group)
    .bind(&part.text)
    .bind(&part.description)
    .bind(&part.sit_name)
    .bind(&part.touch_name)
    .bind(i64::from(part.flags))
    .bind(&part.creator_id)
    .bind(uuid_text(part.owner_id))
    .bind(uuid_text(part.group_id))
    .bind(uuid_text(part.last_owner_id))
    .bind(uuid_text(part.rezzer_id))
    .bind(i64::from(part.owner_mask))
    .bind(i64::from(part.next_owner_mask))
    .bind(i64::from(part.group_mask))
    .bind(i64::from(part.everyone_mask))
    .bind(i64::from(part.base_mask))
    .bind(f64::from(part.offset[0]))
    .bind(f64::from(part.offset[1]))
    .bind(f64::from(part.offset[2]))
    .bind(f64::from(part.group_position[0]))
    .bind(f64::from(part.group_position[1]))
    .bind(f64::from(part.group_position[2]))
    .bind(f64::from(part.velocity[0]))
    .bind(f64::from(part.velocity[1]))
    .bind(f64::from(part.velocity[2]))
    .bind(f64::from(part.angular_velocity[0]))
    .bind(f64::from(part.angular_velocity[1]))
    .bind(f64::from(part.angular_velocity[2]))
    .bind(f64::from(part.acceleration[0]))
    .bind(f64::from(part.acceleration[1]))
    .bind(f64::from(part.acceleration[2]))
    .bind(f64::from(part.rotation[0]))
    .bind(f64::from(part.rotation[1]))
    .bind(f64::from(part.rotation[2]))
    .bind(f64::from(part.rotation[3]))
    .bind(f64::from(part.sit_target_position[0]))
    .bind(f64::from(part.sit_target_position[1]))
    .bind(f64::from(part.sit_target_position[2]))
    .bind(f64::from(part.sit_target_rotation[3]))
    .bind(f64::from(part.sit_target_rotation[0]))
    .bind(f64::from(part.sit_target_rotation[1]))
    .bind(f64::from(part.sit_target_rotation[2]))
    .bind(explicit_sit(part))
    .bind(f64::from(part.stand_offset[0]))
    .bind(f64::from(part.stand_offset[1]))
    .bind(f64::from(part.stand_offset[2]))
    .bind(f64::from(part.sit_active_range))
    .bind(channel(part.color, 16))
    .bind(channel(part.color, 8))
    .bind(channel(part.color, 0))
    .bind(channel(part.color, 24))
    .bind(i64::from(part.pay_price[0]))
    .bind(i64::from(part.pay_price[1]))
    .bind(i64::from(part.pay_price[2]))
    .bind(i64::from(part.pay_price[3]))
    .bind(i64::from(part.pay_price[4]))
    .bind(STANDARD.encode(&part.texture_animation))
    .bind(STANDARD.encode(&part.particles))
    .bind(f64::from(part.camera_eye[0]))
    .bind(f64::from(part.camera_eye[1]))
    .bind(f64::from(part.camera_eye[2]))
    .bind(f64::from(part.camera_at[0]))
    .bind(f64::from(part.camera_at[1]))
    .bind(f64::from(part.camera_at[2]))
    .bind(sound)
    .bind(gain)
    .bind(bit(part.force_mouselook))
    .bind(i64::from(part.script_access_pin))
    .bind(bit(part.allowed_drop))
    .bind(bit(part.die_at_edge))
    .bind(i64::from(part.sale_price))
    .bind(i64::from(part.sale_type))
    .bind(i64::from(part.click_action))
    .bind(i64::from(part.material))
    .bind(uuid_text(part.collision_sound))
    .bind(f64::from(part.collision_sound_volume))
    .bind(bit(part.volume_detect))
    .bind(&part.media_url)
    .bind(f64::from(part.attached_pos[0]))
    .bind(f64::from(part.attached_pos[1]))
    .bind(f64::from(part.attached_pos[2]))
    .bind(part.raw.dyn_attrs.as_deref())
    .bind(i64::from(part.physics_shape_type))
    .bind(f64::from(part.density))
    .bind(f64::from(part.gravity_modifier))
    .bind(f64::from(part.friction))
    .bind(f64::from(part.restitution))
    .bind(keyframe)
    .bind(bit(part.pass_touches))
    .bind(bit(part.pass_collisions))
    .bind(i64::from(part.rotation_axis_locks))
    .bind(vehicle)
    .bind(inertia)
    .bind(i64::from(part.pseudo_crc.unwrap_or(0)))
    .bind(animations)
    .bind(part.raw.linkset_data.as_deref())
    .bind(start)
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    Ok(())
}

async fn insert_shape(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    part: &ObjectPart,
) -> Result<(), ObjectError> {
    let shape = &part.shape;
    sqlx::query(
        "INSERT INTO primshapes (
            UUID, Shape, ScaleX, ScaleY, ScaleZ, PCode, PathBegin, PathEnd, PathScaleX, PathScaleY,
            PathShearX, PathShearY, PathSkew, PathCurve, PathRadiusOffset, PathRevolutions,
            PathTaperX, PathTaperY, PathTwist, PathTwistBegin, ProfileBegin, ProfileEnd,
            ProfileCurve, ProfileHollow, State, LastAttachPoint, Texture, ExtraParams, Media, MatOvrd
        ) VALUES (
            ?1, 0, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29
        )",
    )
    .bind(uuid_text(part.uuid))
    .bind(f64::from(shape.scale[0]))
    .bind(f64::from(shape.scale[1]))
    .bind(f64::from(shape.scale[2]))
    .bind(i64::from(shape.pcode))
    .bind(i64::from(shape.path_begin))
    .bind(i64::from(shape.path_end))
    .bind(i64::from(shape.path_scale_x))
    .bind(i64::from(shape.path_scale_y))
    .bind(i64::from(shape.path_shear_x))
    .bind(i64::from(shape.path_shear_y))
    .bind(i64::from(shape.path_skew))
    .bind(i64::from(shape.path_curve))
    .bind(i64::from(shape.path_radius_offset))
    .bind(i64::from(shape.path_revolutions))
    .bind(i64::from(shape.path_taper_x))
    .bind(i64::from(shape.path_taper_y))
    .bind(i64::from(shape.path_twist))
    .bind(i64::from(shape.path_twist_begin))
    .bind(i64::from(shape.profile_begin))
    .bind(i64::from(shape.profile_end))
    .bind(i64::from(shape.profile_curve))
    .bind(i64::from(shape.profile_hollow))
    .bind(i64::from(shape.state))
    .bind(i64::from(shape.last_attach_point))
    .bind(&shape.texture)
    .bind(&shape.extra_params)
    .bind(part.raw.media.as_deref())
    .bind(part.raw.mat_ovrd.as_deref())
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    Ok(())
}

async fn insert_item(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    part: &ObjectPart,
    item: &InventoryItem,
) -> Result<(), ObjectError> {
    sqlx::query(
        "INSERT INTO primitems (
            itemID, primID, assetID, parentFolderID, invType, assetType, name, description,
            creationDate, creatorID, ownerID, lastOwnerID, groupID, nextPermissions,
            currentPermissions, basePermissions, everyonePermissions, groupPermissions, flags,
            experienceID
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20
        )",
    )
    .bind(uuid_text(item.item_id))
    .bind(uuid_text(part.uuid))
    .bind(uuid_text(item.asset_id))
    .bind(uuid_text(item.parent_id))
    .bind(i64::from(item.inv_type))
    .bind(i64::from(item.asset_type))
    .bind(&item.name)
    .bind(&item.description)
    .bind(i64::from(item.creation_date))
    .bind(&item.creator_id)
    .bind(uuid_text(item.owner_id))
    .bind(uuid_text(item.last_owner_id))
    .bind(uuid_text(item.group_id))
    .bind(i64::from(item.next_permissions))
    .bind(i64::from(item.current_permissions))
    .bind(i64::from(item.base_permissions))
    .bind(i64::from(item.everyone_permissions))
    .bind(i64::from(item.group_permissions))
    .bind(i64::from(item.flags))
    .bind(uuid_text(item.experience_id))
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    Ok(())
}

async fn insert_default_parcel(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    region: &str,
    parcel: &DefaultParcel,
) -> Result<(), ObjectError> {
    let bitmap = vec![0xff_u8; DEFAULT_BITMAP_LEN];
    let zero = uuid_text(Uuid::nil());
    sqlx::query(
        "INSERT INTO land (
            UUID, RegionUUID, LocalLandID, Bitmap, Name, Desc, OwnerUUID, IsGroupOwned, Area,
            AuctionID, Category, ClaimDate, ClaimPrice, GroupUUID, SalePrice, LandStatus, LandFlags,
            LandingType, MediaAutoScale, MediaTextureUUID, MediaURL, MusicURL, PassHours, PassPrice,
            SnapshotUUID, UserLocationX, UserLocationY, UserLocationZ, UserLookAtX, UserLookAtY,
            UserLookAtZ, AuthbuyerID, OtherCleanTime, Dwell, MediaType, MediaDescription, MediaSize,
            MediaLoop, ObscureMusic, ObscureMedia, SeeAVs, AnyAVSounds, GroupAVSounds, environment
        ) VALUES (
            ?1, ?2, ?3, ?4, 'Your Parcel', '', ?5, ?6, ?7, 0, 0, ?8, 0, ?9, 0, 0, ?10,
            2, 0, ?11, '', '', 0, 0, ?12, 0, 0, 0, 0, 0, 0, ?13, 0, 0, 'none/none', '', '0,0',
            0, 0, 0, 1, 1, 1, ''
        )",
    )
    .bind(uuid_text(parcel.id))
    .bind(region)
    .bind(i64::from(parcel.local_id))
    .bind(&bitmap)
    .bind(uuid_text(parcel.owner))
    .bind("False")
    .bind(DEFAULT_PARCEL_AREA)
    .bind(i64::from(parcel.claim_date))
    .bind(&zero)
    .bind(i64::from(DEFAULT_PARCEL_FLAGS))
    .bind(&zero)
    .bind(&zero)
    .bind(&zero)
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    Ok(())
}

/// NULL when the stored flag matches the offset and rotation. An active target
/// at a zero offset is the state those columns do not give, so it is stored.
pub(crate) fn explicit_sit(part: &ObjectPart) -> Option<i32> {
    let derived = part.sit_target_position.iter().any(|value| *value != 0.0)
        || part.sit_target_rotation[0] != 0.0
        || part.sit_target_rotation[1] != 0.0
        || part.sit_target_rotation[2] != 0.0;
    if part.sit_target_active == derived {
        None
    } else if part.sit_target_active {
        Some(1)
    } else {
        Some(0)
    }
}

pub(crate) fn bit(value: bool) -> i64 {
    i64::from(u8::from(value))
}

pub(crate) fn channel(color: u32, shift: u32) -> i64 {
    i64::from(((color >> shift) & 0xff) as u8)
}

pub(crate) fn uuid_text(id: Uuid) -> String {
    id.as_hyphenated().to_string()
}

/// `FillPrimCommand`'s `LoopedSound` pair, shared by the MySQL and PostgreSQL
/// store paths: the stored sound and gain when `SoundFlags & 1` says looped,
/// the zero UUID and `0.0f` otherwise, whatever the stored id is. The two
/// backends spell the UUID differently — MySQL's column is `char(36)` and takes
/// [`uuid_text`], PostgreSQL's is `uuid` and takes the value — so the rule lives
/// here once and each side formats it.
pub(crate) fn looped_sound(part: &ObjectPart) -> (Uuid, f64) {
    if part.sound_flags & 1 != 0 {
        (part.sound, part.sound_gain)
    } else {
        (Uuid::nil(), 0.0)
    }
}

fn store(error: sqlx::Error) -> ObjectError {
    ObjectError::Store(error.to_string())
}

/// `quote()` of every column of the five region tables, in `cid` order.
/// Both sides of a comparison call this, so the text does not depend on which
/// process wrote the file. An empty table still has a header line.
///
/// A REAL is the one value whose SQLite text depends on the host: `quote()`
/// and `printf('%!.15g')` take their digits from an 80-bit `long double` on
/// x86 Linux and from double-double arithmetic on macOS and Windows, so even
/// the 15-digit text of a subnormal can end in a different digit. The dump
/// therefore reads each REAL as its double and writes the text itself (see
/// [`real_text`]).
pub async fn column_dump(pool: &Pool) -> Result<String, ObjectError> {
    use sqlx::Row;

    let Some(sqlite) = pool.sqlite() else {
        return Err(ObjectError::Store("connection is not SQLite".to_owned()));
    };
    const TABLES: [&str; 5] = ["prims", "primshapes", "primitems", "land", "landaccesslist"];
    let mut out = String::new();
    for table in TABLES {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(table);
        out.push('\n');
        let info = format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid");
        let names: Vec<String> = sqlx::query_scalar(&info)
            .fetch_all(sqlite)
            .await
            .map_err(store)?;
        if names.is_empty() {
            continue;
        }
        let exprs: Vec<String> = names
            .iter()
            .map(|name| {
                let column = quote_ident(name);
                format!("quote({column}), CASE WHEN typeof({column}) = 'real' THEN {column} END")
            })
            .collect();
        let order: Vec<String> = names.iter().map(|name| quote_ident(name)).collect();
        let sql = format!(
            "SELECT {} FROM {} ORDER BY {}",
            exprs.join(", "),
            quote_ident(table),
            order.join(", ")
        );
        let rows = sqlx::query(&sql).fetch_all(sqlite).await.map_err(store)?;
        for row in rows {
            for index in 0..names.len() {
                if index > 0 {
                    out.push('\t');
                }
                let base = index * 2;
                let real: Option<f64> = row.try_get(base + 1).map_err(store)?;
                match real {
                    Some(real) if real.is_finite() => out.push_str(&real_text(real)),
                    _ => {
                        let quoted: String = row.try_get(base).map_err(store)?;
                        out.push_str(&quoted);
                    }
                }
            }
            out.push('\n');
        }
    }
    Ok(out)
}

/// The text of one finite REAL in [`column_dump`], built from the stored
/// double alone. It is SQLite's `%!.15g` form with correctly rounded digits
/// when that reads back to the same double, as `quote()` writes it, and
/// otherwise the shortest digits that read back exactly, in `quote()`'s
/// `d.ddde-XX` form. Rust's float formatting is exact, so the text is the same
/// on every host.
fn real_text(value: f64) -> String {
    let short = sqlite_g15(value);
    if short.parse::<f64>().ok() == Some(value) {
        return short;
    }
    let (digits, exponent) = decimal_digits(&format!("{:e}", value.abs()));
    exponent_text(value < 0.0, &digits, exponent)
}

/// SQLite's `printf('%!.15g')` of a finite double: 15 significant digits,
/// fixed notation for decimal exponents -4 to 14 and `d.ddde+XX` otherwise,
/// trailing zeros dropped but at least one digit after the point. A negative
/// zero has no sign, as in SQLite.
fn sqlite_g15(value: f64) -> String {
    if value == 0.0 {
        return "0.0".to_owned();
    }
    let (digits, exponent) = decimal_digits(&format!("{:.14e}", value.abs()));
    let negative = value < 0.0;
    if !(-4..=14).contains(&exponent) {
        return exponent_text(negative, &digits, exponent);
    }
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    let (whole, fraction) = if exponent < 0 {
        let zeros = "0".repeat(exponent.unsigned_abs() as usize - 1);
        ("0".to_owned(), format!("{zeros}{digits}"))
    } else {
        let split = (exponent as usize + 1).min(digits.len());
        (digits[..split].to_owned(), digits[split..].to_owned())
    };
    text.push_str(&whole);
    text.push('.');
    text.push_str(&trimmed_fraction(&fraction));
    text
}

/// The significant digits and decimal exponent of Rust's `{:e}` text of a
/// non-negative double, such as `"6.000000238418579e-1"`.
fn decimal_digits(text: &str) -> (String, i32) {
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    // Rust always writes an exponent it can read back; zero stands in for none.
    let exponent = exponent.parse::<i32>().unwrap_or(0);
    (digits, exponent)
}

/// `d.ddde+XX` with trailing zeros dropped from the fraction but at least one
/// fraction digit, and at least two exponent digits, as SQLite writes it.
fn exponent_text(negative: bool, digits: &str, exponent: i32) -> String {
    let (first, rest) = digits.split_at(digits.len().min(1));
    let sign = if exponent < 0 { '-' } else { '+' };
    let minus = if negative { "-" } else { "" };
    format!(
        "{minus}{first}.{}e{sign}{:02}",
        trimmed_fraction(rest),
        exponent.unsigned_abs()
    )
}

fn trimmed_fraction(fraction: &str) -> String {
    let trimmed = fraction.trim_end_matches('0');
    if trimmed.is_empty() {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> BackupFacts {
        BackupFacts {
            backup: true,
            deleted: false,
            in_transit: false,
            uuid_zero: false,
            temporary: false,
            selected: false,
            attachment: false,
            dirty: true,
            use_backup: true,
            forced: false,
            shutting_down: false,
            min_ticks: 100,
            max_ticks: 1_000,
            now: 100,
            last_changed: 100,
            first_changed: 100,
        }
    }

    #[test]
    fn the_frame_trigger_is_the_two_hundred_frame_default() {
        assert!(periodic_due(
            true,
            DEFAULT_BACKUP_FRAMES,
            DEFAULT_BACKUP_FRAMES
        ));
        assert!(!periodic_due(
            true,
            DEFAULT_BACKUP_FRAMES - 1,
            DEFAULT_BACKUP_FRAMES
        ));
        assert!(periodic_due(
            true,
            DEFAULT_BACKUP_FRAMES * 2,
            DEFAULT_BACKUP_FRAMES
        ));
        assert!(!periodic_due(
            false,
            DEFAULT_BACKUP_FRAMES,
            DEFAULT_BACKUP_FRAMES
        ));
        assert!(!periodic_due(true, DEFAULT_BACKUP_FRAMES, 0));
        assert_eq!(
            backup_interval(i64::try_from(DEFAULT_BACKUP_FRAMES).unwrap()).unwrap(),
            DEFAULT_BACKUP_FRAMES
        );
        assert!(backup_interval(0).is_err());
        assert!(backup_interval(-1).is_err());
        assert!(backup_interval(i64::try_from(MAX_BACKUP_FRAMES).unwrap() + 1).is_err());
    }

    #[test]
    fn a_forced_save_is_not_the_periodic_window() {
        let mut facts = quiet();
        assert!(!persists(&facts));
        facts.now = 201;
        assert!(persists(&facts));
        facts.forced = true;
        facts.now = 100;
        assert!(persists(&facts));
        facts.use_backup = false;
        assert!(!persists(&facts));
        facts.use_backup = true;
        facts.dirty = false;
        assert!(!persists(&facts));
        facts.dirty = true;
        facts.temporary = true;
        assert!(!persists(&facts));
        facts.temporary = false;
        facts.backup = false;
        assert!(!persists(&facts));
        facts.backup = true;
        facts.deleted = true;
        assert!(!persists(&facts));
        facts.deleted = false;
        facts.in_transit = true;
        assert!(!persists(&facts));
        facts.in_transit = false;
        facts.uuid_zero = true;
        assert!(!persists(&facts));
    }

    #[test]
    fn selected_and_attached_groups_wait_for_the_forced_save() {
        let mut facts = quiet();
        facts.now = 10_000;
        facts.selected = true;
        assert!(!persists(&facts));
        facts.forced = true;
        assert!(persists(&facts));
        facts.forced = false;
        facts.selected = false;
        facts.attachment = true;
        assert!(!persists(&facts));
        facts.forced = true;
        assert!(persists(&facts));
        facts.forced = false;
        facts.attachment = false;
        facts.shutting_down = true;
        facts.now = 100;
        assert!(persists(&facts));
        facts.selected = true;
        assert!(!persists(&facts));
    }

    #[test]
    fn an_empty_region_uses_the_float_factor_of_two() {
        let min = DEFAULT_MIN_SECONDS * TICKS_PER_SECOND;
        let max = DEFAULT_MAX_SECONDS * TICKS_PER_SECOND;
        assert_eq!(persist_window(min, max, false), (min, max));
        let (empty_min, empty_max) = persist_window(min, max, true);
        assert_eq!(empty_min, (min as f32 * 2.0) as i64);
        assert_eq!(empty_max, (max as f32 * 2.0) as i64);
        let mut facts = quiet();
        facts.min_ticks = empty_min;
        facts.max_ticks = empty_max;
        facts.last_changed = 0;
        facts.first_changed = 0;
        facts.now = empty_min + 1;
        assert!(!persists(&facts));
        facts.last_changed = 1;
        facts.first_changed = 1;
        facts.now = empty_min + 1;
        assert!(!persists(&facts));
        facts.now = empty_min + 2;
        assert!(persists(&facts));
        facts.min_ticks = 0;
        facts.max_ticks = 0;
        facts.last_changed = 1;
        facts.first_changed = 1;
        facts.now = min + 1;
        assert!(!persists(&facts));
        facts.now = min + 2;
        assert!(persists(&facts));
    }

    #[test]
    fn a_real_dump_is_the_same_on_every_host() {
        let value = f64::from(0.6_f32);
        // `%!.15g` does not read back, so x86 Linux and macOS `quote()` differ.
        assert_eq!(real_text(value), "6.000000238418579e-01");
        assert_eq!(real_text(-value), "-6.000000238418579e-01");
        // The 15-digit text of this subnormal ends in 6 with an 80-bit
        // `long double` and in 5 with double-double arithmetic; both read
        // back, so the dump must not take either from SQLite.
        let subnormal = f64::from_bits(0xc9);
        assert_eq!(real_text(subnormal), "9.93071948140906e-322");
        assert_eq!(real_text(5e-324), "4.94065645841247e-324");
        assert_eq!(real_text(1.5e300), "1.5e+300");
        assert_eq!(real_text(-0.0), "0.0");
    }

    #[test]
    fn the_real_text_is_sqlite_fifteen_digit_g() {
        // Each expected text is `printf('%!.15g', x)` from SQLite 3.54.
        for (value, text) in [
            (1e15, "1.0e+15"),
            (1e16, "1.0e+16"),
            (1.5e17, "1.5e+17"),
            (1e14, "100000000000000.0"),
            (123_456_789_012_345_680.0, "1.23456789012346e+17"),
            (1e-4, "0.0001"),
            (1.25e-5, "1.25e-05"),
            (0.0, "0.0"),
            (-0.0, "0.0"),
            (0.1, "0.1"),
            (1e100, "1.0e+100"),
            (999_999_999_999_999.4, "999999999999999.0"),
            (9_999_999_999_999_995.0, "1.0e+16"),
            (128.0, "128.0"),
            (0.25, "0.25"),
            (-2.5, "-2.5"),
        ] {
            assert_eq!(sqlite_g15(value), text, "{value:e}");
        }
    }

    #[test]
    fn the_default_parcel_is_the_256_metre_constructor() {
        assert_eq!(DEFAULT_PARCEL_FLAGS, 671_096_907);
        assert_eq!(DEFAULT_PARCEL_AREA, 65_536);
        assert_eq!(DEFAULT_BITMAP_LEN, 512);
        assert_eq!(DEFAULT_PARCEL_NAME, "Your Parcel");
        assert_eq!(DEFAULT_PARCEL_MEDIA_TYPE, "none/none");
        assert_eq!(DEFAULT_PARCEL_LANDING_TYPE, 2);
    }

    /// `FillPrimCommand` keys `LoopedSound` on `SoundFlags & 1`, not on the
    /// stored id: a flagged part keeps its gain even at the zero sound, and an
    /// unflagged part stores the zero UUID and `0.0` whatever its id is. Both
    /// the MySQL and the PostgreSQL store path read this one rule.
    #[test]
    fn the_looping_sound_follows_the_flag_not_the_id() {
        let mut part = crate::xml::blank_part();
        let sound = Uuid::from_u128(0x75);
        part.sound = sound;
        part.sound_gain = 0.25;

        part.sound_flags = 0;
        assert_eq!(looped_sound(&part), (Uuid::nil(), 0.0));

        part.sound_flags = 1;
        assert_eq!(looped_sound(&part), (sound, 0.25));

        part.sound = Uuid::nil();
        part.sound_gain = 0.5;
        assert_eq!(looped_sound(&part), (Uuid::nil(), 0.5));
    }

    const REGION: &str = "00000000-0000-0000-0000-000000000074";

    fn fixture_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/persist")
    }

    async fn open_copy(name: &str) -> (ferroan_testkit::TempDir, ferroan_db::Pool) {
        let dir = ferroan_testkit::TempDir::new(&format!("ferroan-persist-{name}"));
        let path = dir.path().join("store.db");
        std::fs::copy(fixture_dir().join("seeded.db"), &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        (dir, pool)
    }

    /// The persist fixture's environment text, in the notation the regionstore
    /// fixture's parcel carries: the loader keeps it when it parses a version.
    const ENVIRONMENT: &str = "<? llsd/notation ?>{\"env_version\":i7}";

    /// The seeded row loaded the way the region loads it: the 256 m
    /// whole-region default parcel at local id 1, with its stored bitmap.
    async fn seeded_land(connection: &str, region: Uuid) -> crate::parcels::ParcelMap {
        crate::parcels::open_stored_parcels_at(
            Some(connection),
            crate::objects::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            uuid::uuid!("00000000-0000-0000-0000-000000000210"),
            1_700_000_000,
        )
        .await
        .expect("the seeded row loads")
    }

    /// Q648: `store_land_object` is the write a default-parcel edit queues and
    /// `StoreLandObject` (SQLiteSimulationData.cs 1073-1127) answers: one
    /// upsert on the `UUID` primary key (`createLandTable` sets it, and
    /// `Rows.Find` answers the same row), the row refilled column for column,
    /// and the access rows rewritten in first-occurrence order with exact
    /// `(agent, flags)` duplicates dropped once — the pin's `HashSet`
    /// behaviour, which its own comment says keeps the next save's delete
    /// from missing a row.
    #[tokio::test]
    async fn the_store_write_refills_the_row_and_rewrites_the_access_list() {
        let (dir, pool) = open_copy("land-refill").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let connection = format!("Data Source={}/store.db;Version=3", dir.path().display());
        let agent_a = uuid::uuid!("00000000-0000-0000-0000-0000000000a1");
        let agent_b = uuid::uuid!("00000000-0000-0000-0000-0000000000b2");
        let parcel = {
            let map = seeded_land(&connection, region).await;
            let mut parcel = map.default_parcel().cloned().expect("the seeded row");
            parcel.name = "Renamed by the edit".into();
            parcel.category = 3;
            parcel.group_owned = true;
            parcel.media_size = [1024, 768];
            parcel.other_clean_time = 99;
            parcel.dwell = 3.5;
            parcel.environment = Some(ENVIRONMENT.into());
            parcel.access = vec![
                crate::parcels::LandAccess {
                    agent: agent_a,
                    flags: 1,
                    expires: 0,
                },
                crate::parcels::LandAccess {
                    agent: agent_b,
                    flags: 2,
                    expires: 0,
                },
                crate::parcels::LandAccess {
                    agent: agent_a,
                    flags: 1,
                    expires: 0,
                },
                crate::parcels::LandAccess {
                    agent: agent_a,
                    flags: 2,
                    expires: 0,
                },
            ];
            parcel
        };
        // Two bytes the row did not arrive with: the write returns the bytes
        // it is given, not the writer's 512-byte fallback.
        let bitmap = vec![0x82u8, 0x01];
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel,
                bitmap: Some(bitmap.clone()),
            },
        )
        .await
        .unwrap();

        let sqlite = pool.sqlite().unwrap();
        let land_id = "00000000-0000-0000-0000-0000000000c1";
        let name: String =
            sqlx::query_scalar("SELECT Name FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(name, "Renamed by the edit");
        let category: i64 =
            sqlx::query_scalar("SELECT Category FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(category, 3);
        let group_owned: String =
            sqlx::query_scalar("SELECT IsGroupOwned FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(group_owned, "True", "the pin writes bool.ToString()");
        let media_size: String =
            sqlx::query_scalar("SELECT MediaSize FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(
            media_size, "1024,768",
            "the pin's comma-joined width,height"
        );
        let environment: String =
            sqlx::query_scalar("SELECT environment FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(environment, ENVIRONMENT);
        let clean: i64 =
            sqlx::query_scalar("SELECT OtherCleanTime FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(clean, 99);
        let dwell: i64 =
            sqlx::query_scalar("SELECT Dwell FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(
            dwell, 4,
            "the float lands in an Int32 column (createLandTable, line 1518): \
             banker's rounding as Convert.ToInt32 does, 3.5 to 4"
        );
        let stored_bitmap: Vec<u8> =
            sqlx::query_scalar("SELECT Bitmap FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(land_id)
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(stored_bitmap, bitmap);
        let agents: Vec<String> = sqlx::query_scalar(
            "SELECT AccessUUID FROM landaccesslist WHERE LandUUID = ?1 COLLATE NOCASE ORDER BY rowid",
        )
        .bind(land_id)
        .fetch_all(sqlite)
        .await
        .unwrap();
        assert_eq!(
            agents,
            vec![
                agent_a.to_string(),
                agent_b.to_string(),
                agent_a.to_string()
            ],
            "first-occurrence order"
        );
        let flags: Vec<i64> = sqlx::query_scalar(
            "SELECT Flags FROM landaccesslist WHERE LandUUID = ?1 COLLATE NOCASE ORDER BY rowid",
        )
        .bind(land_id)
        .fetch_all(sqlite)
        .await
        .unwrap();
        assert_eq!(flags, vec![1, 2, 2], "the exact duplicate is dropped once");
        pool.close().await;
    }

    /// Q224: `RemoveLandObject` on SQLite (`SQLiteSimulationData.cs` 1029-1067)
    /// takes the parcel's `land` row and every `landaccesslist` row whose
    /// `LandUUID` matches, in one `Commit()` whose adapter updates run `landDa`
    /// before `landAccessListDa` (1170-1173). The witness stores a parcel with a
    /// duplicate access pair first, so the delete has rows of both kinds to take.
    #[tokio::test]
    async fn the_removal_takes_the_parcels_land_row_and_its_access_list() {
        let (dir, pool) = open_copy("land-remove").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let connection = format!("Data Source={}/store.db;Version=3", dir.path().display());
        let agent = uuid::uuid!("00000000-0000-0000-0000-0000000000a1");
        let mut parcel = {
            let map = seeded_land(&connection, region).await;
            map.default_parcel().cloned().expect("the seeded row")
        };
        // Three entries, the first repeated exactly, so the dedup at 1114-1118
        // leaves two rows: the delete has a pair of them to take, and the count
        // before it proves the dedup ran rather than assuming it.
        parcel.access = vec![
            crate::parcels::LandAccess {
                agent,
                flags: 1,
                expires: 0,
            },
            crate::parcels::LandAccess {
                agent,
                flags: 2,
                expires: 0,
            },
            crate::parcels::LandAccess {
                agent,
                flags: 1,
                expires: 0,
            },
        ];
        let parcel_id = parcel.id;
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel,
                bitmap: None,
            },
        )
        .await
        .unwrap();

        let sqlite = pool.sqlite().unwrap();
        let seeded: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM landaccesslist WHERE LandUUID = ?1 COLLATE NOCASE",
        )
        .bind(uuid_text(parcel_id))
        .fetch_one(sqlite)
        .await
        .unwrap();
        assert_eq!(
            seeded, 2,
            "three entries in, two rows: the exact duplicate is dropped once, \
             as the pin's HashSet drops it"
        );

        remove_land_object(&pool, parcel_id).await.unwrap();

        let rows: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM land WHERE UUID = ?1 COLLATE NOCASE), \
             (SELECT COUNT(*) FROM landaccesslist WHERE LandUUID = ?1 COLLATE NOCASE)",
        )
        .bind(uuid_text(parcel_id))
        .fetch_one(sqlite)
        .await
        .unwrap();
        assert_eq!(
            rows,
            (0, 0),
            "the land row and the access rows both go, as the pin's two deletes do"
        );
        pool.close().await;
    }

    /// A removal reaches only the parcel it names: the pin's two deletes match on
    /// the `UUID`/`LandUUID` alone, with no region predicate, so a second
    /// parcel's rows in the same file stand.
    #[tokio::test]
    async fn a_removal_leaves_another_parcels_rows_alone() {
        let (dir, pool) = open_copy("land-remove-other").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let connection = format!("Data Source={}/store.db;Version=3", dir.path().display());
        let seeded = {
            let map = seeded_land(&connection, region).await;
            map.default_parcel().cloned().expect("the seeded row")
        };
        let gone = seeded.id;
        let mut kept = seeded.clone();
        kept.id = uuid::uuid!("00000000-0000-0000-0000-0000000000c2");
        for parcel in [&seeded, &kept] {
            let mut parcel = parcel.clone();
            parcel.access = vec![crate::parcels::LandAccess {
                agent: uuid::uuid!("00000000-0000-0000-0000-0000000000a1"),
                flags: 2,
                expires: 0,
            }];
            store_land_object(
                &pool,
                region,
                &StoredLand {
                    parcel,
                    bitmap: None,
                },
            )
            .await
            .unwrap();
        }

        remove_land_object(&pool, gone).await.unwrap();

        let sqlite = pool.sqlite().unwrap();
        let left: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind(uuid_text(kept.id))
                .fetch_one(sqlite)
                .await
                .unwrap();
        let access: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM landaccesslist WHERE LandUUID = ?1 COLLATE NOCASE",
        )
        .bind(uuid_text(kept.id))
        .fetch_one(sqlite)
        .await
        .unwrap();
        assert_eq!((left, access), (1, 1), "the other parcel is untouched");
        pool.close().await;
    }

    /// Q224's removal bound. The pin's list is unbounded
    /// (`LandManagementModule.cs` 876-895); Ferroan refuses past
    /// [`MAX_LAND_REMOVALS`] and keeps what fits, reporting the observed count
    /// through `region.land-removals`.
    #[test]
    fn the_removal_queue_keeps_what_fits_and_refuses_the_rest() {
        // The last case reports a refusal, so this test moves a process-global
        // counter. Every test that reads one holds `crate::parcels::limits_lock`
        // across its delta, and this one holds it too: without it a refusal here
        // can land inside another test's read window and redden it.
        let _limits = crate::parcels::limits_lock();
        assert_eq!(
            land_removals_accepted(0, crate::persist::MAX_LAND_REMOVALS as usize),
            crate::persist::MAX_LAND_REMOVALS as usize
        );
        assert_eq!(land_removals_accepted(3, 2), 2);
        assert_eq!(
            land_removals_accepted(crate::persist::MAX_LAND_REMOVALS as usize, 1),
            0,
            "a full queue refuses everything it is offered"
        );
    }

    /// Q224's store bound, the same shape and for the same reason. The pin holds
    /// no queue here at all — its `StoreLandObject` is a synchronous call on the
    /// edit's own thread (`Scene.cs` 953) — so [`MAX_PENDING_LAND_STORES`] is
    /// Ferroan's, and the excess is refused through `region.land-stores` with the
    /// observed count rather than growing the list without bound.
    /// `the_store_list_refuses_past_its_bound_and_keeps_what_fits` drives the
    /// door the frame uses. Both hold the readout's lock: this test reports a
    /// refusal and that one asserts a delta on the one counter.
    #[test]
    fn the_store_queue_keeps_what_fits_and_refuses_the_rest() {
        // As the removal test above: the last case reports a refusal, so the
        // counter is moved under the lock every counter-reading test takes.
        let _limits = crate::parcels::limits_lock();
        assert_eq!(
            land_stores_accepted(0, crate::persist::MAX_PENDING_LAND_STORES as usize),
            crate::persist::MAX_PENDING_LAND_STORES as usize
        );
        assert_eq!(land_stores_accepted(3, 2), 2);
        assert_eq!(
            land_stores_accepted(crate::persist::MAX_PENDING_LAND_STORES as usize, 1),
            0,
            "a full list refuses everything it is offered"
        );
    }

    /// A row the file never held: the pin's `Rows.Find` answers null and the
    /// write takes the Add branch. With no stored bytes — what the generated
    /// default parcel of a fresh region carries before Q74's first write —
    /// the writer supplies the 256 m whole-region bitmap.
    #[tokio::test]
    async fn the_store_write_inserts_a_missing_row_with_the_whole_region_bitmap() {
        let (dir, pool) = open_copy("land-insert").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let connection = format!("Data Source={}/store.db;Version=3", dir.path().display());
        let parcel = {
            let map = seeded_land(&connection, region).await;
            let mut parcel = map.default_parcel().cloned().expect("the seeded row");
            parcel.id = uuid::uuid!("00000000-0000-0000-0000-0000000000d2");
            parcel.name = "Written into an empty file".into();
            parcel
        };
        let sqlite = pool.sqlite().unwrap();
        sqlx::query("DELETE FROM land WHERE UUID = ?1 COLLATE NOCASE")
            .bind("00000000-0000-0000-0000-0000000000c1")
            .execute(sqlite)
            .await
            .unwrap();
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel,
                bitmap: None,
            },
        )
        .await
        .unwrap();
        let bitmap: Vec<u8> =
            sqlx::query_scalar("SELECT Bitmap FROM land WHERE UUID = ?1 COLLATE NOCASE")
                .bind("00000000-0000-0000-0000-0000000000d2")
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(bitmap, vec![0xff_u8; DEFAULT_BITMAP_LEN]);
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM land WHERE RegionUUID = ?1 COLLATE NOCASE")
                .bind(uuid_text(region))
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(count, 1, "the Add branch added one row, not two");
        pool.close().await;
    }

    /// The write reads back through the loader the region itself uses: the
    /// edited fields arrive as the writer stored them, the access list keeps
    /// its order and deduplication, and the bitmap comes back as stored.
    #[tokio::test]
    async fn the_store_write_round_trips_through_the_loader() {
        let (dir, pool) = open_copy("land-roundtrip").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let connection = format!("Data Source={}/store.db;Version=3", dir.path().display());
        let agent_a = uuid::uuid!("00000000-0000-0000-0000-0000000000a1");
        let agent_b = uuid::uuid!("00000000-0000-0000-0000-0000000000b2");
        let parcel = {
            let map = seeded_land(&connection, region).await;
            let mut parcel = map.default_parcel().cloned().expect("the seeded row");
            parcel.name = "Round tripped".into();
            parcel.flags = 12_345_678;
            parcel.category = 4;
            parcel.pass_hours = 1.5;
            parcel.other_clean_time = 321;
            parcel.environment = Some(ENVIRONMENT.into());
            parcel.access = vec![
                crate::parcels::LandAccess {
                    agent: agent_a,
                    flags: 1,
                    expires: 0,
                },
                crate::parcels::LandAccess {
                    agent: agent_b,
                    flags: 2,
                    expires: 0,
                },
            ];
            parcel
        };
        // Eight bytes, distinct from the 512-byte fallback: what the writer
        // stores is what the loader reads back.
        let bitmap = vec![0x42u8; 8];
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel,
                bitmap: Some(bitmap.clone()),
            },
        )
        .await
        .unwrap();
        pool.close().await;

        let map = seeded_land(&connection, region).await;
        let loaded = map.default_parcel().cloned().expect("the rewritten row");
        assert_eq!(loaded.name, "Round tripped");
        assert_eq!(loaded.flags, 12_345_678);
        assert_eq!(loaded.category, 4);
        assert_eq!(loaded.pass_hours, 1.5, "the REAL column holds 1.5 exactly");
        assert_eq!(loaded.other_clean_time, 321);
        assert_eq!(loaded.environment.as_deref(), Some(ENVIRONMENT));
        assert_eq!(loaded.environment_version, 7);
        let agents: Vec<Uuid> = loaded.access.iter().map(|entry| entry.agent).collect();
        assert_eq!(agents, vec![agent_a, agent_b]);
        let flags: Vec<u32> = loaded.access.iter().map(|entry| entry.flags).collect();
        assert_eq!(flags, vec![1, 2]);
        assert_eq!(map.stored_bitmap(1).map(<[u8]>::to_vec), Some(bitmap));
    }

    #[tokio::test]
    async fn a_dirty_save_matches_the_pin9_column_dump() {
        let expected = std::fs::read_to_string(fixture_dir().join("edited-columns.txt")).unwrap();
        let (dir, pool) = open_copy("dirty").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let mut groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let live = groups.clone();
        assert_eq!(live[0].parts[0].pseudo_crc, Some(7401));
        assert_eq!(live[0].parts[1].pseudo_crc, Some(7402));
        let group = groups.first_mut().unwrap();
        group.parts[0].name = "edited root".to_owned();
        stamp_backup_copy(group, || BACKUP_COPY_TICKS);
        assert_eq!(live[0].parts[0].pseudo_crc, Some(7401));
        assert_eq!(live[0].parts[1].pseudo_crc, Some(7402));
        let connection = format!("Data Source={}/store.db;Version=3", dir.path().display());
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        save_groups(&pool, region, &groups).await.unwrap();
        pool.close().await;
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        let reloaded = crate::objects::load_objects(&pool, region).await.unwrap();
        let stamped = Some(backup_copy_crc(BACKUP_COPY_TICKS));
        assert_eq!(reloaded[0].parts[0].name, "edited root");
        assert_eq!(reloaded[0].parts[0].pseudo_crc, stamped);
        assert_eq!(reloaded[0].parts[1].pseudo_crc, stamped);
        let dump = column_dump(&pool).await.unwrap();
        pool.close().await;
        assert_eq!(dump, expected);
    }

    #[tokio::test]
    async fn a_backup_copy_reopens_a_separate_clock_reading_for_each_part() {
        let (dir, pool) = open_copy("per-part-crc").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let mut groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let live = groups.clone();
        let group = groups.first_mut().unwrap();
        let first = BACKUP_COPY_TICKS;
        let second = BACKUP_COPY_TICKS + 1;
        let mut step = 0i64;
        stamp_backup_copy(group, || {
            let tick = if step == 0 { first } else { second };
            step += 1;
            tick
        });
        assert_eq!(step, 2);
        assert_eq!(live[0].parts[0].pseudo_crc, Some(7401));
        assert_eq!(live[0].parts[1].pseudo_crc, Some(7402));
        let connection = format!("Data Source={}/store.db;Version=3", dir.path().display());
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        save_groups(&pool, region, &groups).await.unwrap();
        pool.close().await;
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        let reloaded = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        assert_eq!(
            reloaded[0].parts[0].pseudo_crc,
            Some(backup_copy_crc(first))
        );
        assert_eq!(
            reloaded[0].parts[1].pseudo_crc,
            Some(backup_copy_crc(second))
        );
        assert_ne!(backup_copy_crc(first), backup_copy_crc(second));
    }

    #[tokio::test]
    async fn sopanims_stays_null_and_a_departed_part_remains() {
        let (_dir, pool) = open_copy("rows").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let sqlite = pool.sqlite().unwrap();
        let before: Option<Vec<u8>> = sqlx::query_scalar("SELECT sopanims FROM prims LIMIT 1")
            .fetch_one(sqlite)
            .await
            .unwrap();
        assert!(before.is_none());
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        let child = groups[0].parts[1].uuid;
        let root_only = ObjectGroup {
            from_item_id: groups[0].from_item_id,
            rez_parameter: groups[0].rez_parameter.clone(),
            parts: vec![groups[0].parts[0].clone()],
        };
        save_groups(&pool, region, &[root_only]).await.unwrap();
        let sqlite = pool.sqlite().unwrap();
        let anim: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT sopanims FROM prims WHERE UUID = ?1")
                .bind(uuid_text(groups[0].parts[0].uuid))
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert!(anim.is_none());
        let still: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM prims WHERE UUID = ?1")
            .bind(uuid_text(child))
            .fetch_one(sqlite)
            .await
            .unwrap();
        assert_eq!(still, 1);
        let moved = ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![groups[0].parts[1].clone()],
        };
        save_groups(&pool, region, &[moved]).await.unwrap();
        let group_id: String = sqlx::query_scalar("SELECT SceneGroupID FROM prims WHERE UUID = ?1")
            .bind(uuid_text(child))
            .fetch_one(sqlite)
            .await
            .unwrap();
        assert_eq!(group_id, uuid_text(child));
        let root_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM prims WHERE UUID = ?1")
            .bind(uuid_text(groups[0].parts[0].uuid))
            .fetch_one(sqlite)
            .await
            .unwrap();
        assert_eq!(root_left, 1);
        pool.close().await;
    }

    /// The backup binds the live animation list (Q477): `SerializeAnimations`
    /// over the part's live dictionaries — the started entry's bytes, the
    /// emptied list's `{0}` — and never the load-time blob, which the part
    /// keeps in `raw.sopanims` untouched. The load-time binding would write
    /// what the store loaded, so a script's start or stop would vanish at the
    /// next backup; the garbage blob this test plants is what the old binding
    /// would have written.
    #[tokio::test]
    async fn the_backup_binds_the_live_animation_list() {
        let (_dir, pool) = open_copy("rows").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        let mut part = groups[0].parts[0].clone();
        let entry = crate::ObjectAnimation {
            id: Uuid::from_u128(0x4770_00a1),
            name: "walk".to_owned(),
            sequence: 7,
        };
        part.raw.sopanims = Some(vec![0xde, 0xad]);
        part.animations = Some(vec![entry.clone()]);
        let group = ObjectGroup {
            from_item_id: groups[0].from_item_id,
            rez_parameter: groups[0].rez_parameter.clone(),
            parts: vec![part.clone()],
        };
        save_groups(&pool, region, &[group]).await.unwrap();
        let sqlite = pool.sqlite().unwrap();
        let anim: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT sopanims FROM prims WHERE UUID = ?1")
                .bind(uuid_text(part.uuid))
                .fetch_one(sqlite)
                .await
                .unwrap();
        // `SerializeAnimations`' bytes for the one entry: the u16 count, the
        // id, the name's length byte and its UTF-8.
        let mut want = vec![1u8, 0];
        want.extend_from_slice(entry.id.as_bytes());
        want.push(4);
        want.extend_from_slice(b"walk");
        assert_eq!(
            anim.as_deref(),
            Some(want.as_slice()),
            "the backup did not bind the live animation list"
        );
        // The reload reads the live list back: the entry by id and name, the
        // sequence the load's own counter draws (the blob carries none, as
        // `DeSerializeAnimations` redraws it).
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        let reloaded = groups
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|candidate| candidate.uuid == part.uuid)
            .expect("the part reloads")
            .clone();
        let entries = reloaded.animations.expect("the live list reloads");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, entry.id);
        assert_eq!(entries[0].name, entry.name);
        // The emptied list binds `{0}`, as the pin's non-null empty
        // dictionary does, and reloads as the empty list.
        let mut emptied = part.clone();
        emptied.animations = Some(Vec::new());
        let group = ObjectGroup {
            from_item_id: groups[0].from_item_id,
            rez_parameter: groups[0].rez_parameter.clone(),
            parts: vec![emptied.clone()],
        };
        save_groups(&pool, region, &[group]).await.unwrap();
        let sqlite = pool.sqlite().unwrap();
        let anim: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT sopanims FROM prims WHERE UUID = ?1")
                .bind(uuid_text(emptied.uuid))
                .fetch_one(sqlite)
                .await
                .unwrap();
        assert_eq!(
            anim.as_deref(),
            Some(&[0u8][..]),
            "the emptied list did not bind the serializer's single zero byte"
        );
        pool.close().await;
    }

    /// The production backup chain carries a script's stored write end to
    /// end (Q477): `add_object_animation` on an admitted part rides the posed
    /// overlay — the snapshot keeps the load-time seed — the backup
    /// enumeration (`collect_backup`, the selection `ProcessBackup` makes
    /// before the pin's stores run) resolves the posed part, and the writer
    /// stores the resolved part's live list, as the pin's stores bind
    /// `prim.SerializeAnimations()` over the live dictionaries (SQLite 2389).
    /// The two candidate sources for the binding differ by construction here:
    /// the enumeration's part still holds the seed blob in `raw.sopanims` and
    /// carries the seed plus the write in `animations`, so reverting
    /// `insert_prim` to the blob binding, or the enumeration to the admitted
    /// snapshot, both store the seed and fail this. The sibling test above
    /// plants its part and its group by hand; this one drives the real path
    /// over the group the store loaded, through the real writer and the real
    /// loader.
    #[tokio::test]
    async fn the_backup_chain_carries_a_stored_write_past_the_seed_blob() {
        let (dir, pool) = open_copy("anim-chain").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let mut groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        // The seed, as the load leaves it: the two-entry list and the blob
        // that parses to it, planted on the root of the group the store
        // loaded. The load-time blob stays behind the live list untouched,
        // as the pin's part keeps its stored dictionaries' serialization.
        let seed = vec![
            crate::ObjectAnimation {
                id: Uuid::from_u128(0x4770_00a1),
                name: "walk".to_owned(),
                sequence: 0,
            },
            crate::ObjectAnimation {
                id: Uuid::from_u128(0x4770_00a2),
                name: "run".to_owned(),
                sequence: 0,
            },
        ];
        let seed_blob = crate::xml::animation_bytes(&seed);
        groups[0].parts[0].raw.sopanims = Some(seed_blob.clone());
        groups[0].parts[0].animations = Some(seed.clone());
        let scene = admit_loaded(vec![groups[0].clone()]);
        let root = scene.groups[0].parts[0].local_id;
        // The write, through the production path: a stored part's start
        // rides the posed overlay, and the snapshot keeps the seed pair.
        assert!(scene.add_object_animation(root, Uuid::from_u128(0x4770_00a3), "sit"));
        // The two candidate sources, resolved on the enumeration's own part:
        // the seed blob is still there, and the live list is the seed plus
        // the write — different bytes, so the stored column says which one
        // reached the writer.
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        assert_eq!(prepared.batch.save.len(), 1);
        let saved = prepared.batch.save[0].parts[0].clone();
        assert_eq!(saved.raw.sopanims.as_deref(), Some(seed_blob.as_slice()));
        let live: Vec<(u128, String)> = saved
            .animations
            .as_deref()
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| (entry.id.as_u128(), entry.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            live,
            vec![
                (0x4770_00a1, "walk".to_owned()),
                (0x4770_00a2, "run".to_owned()),
                (0x4770_00a3, "sit".to_owned())
            ]
        );
        // The real writer over the enumeration's output, and the real
        // loader over what the writer stored.
        let stored = reopen_batch(dir.path(), &prepared.batch).await;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].parts.len(), 2);
        let root_stored = &stored[0].parts[0];
        // The serializer's bytes for the three-entry list: the u16 count,
        // then each entry's id, name-length byte and UTF-8 — the written
        // entry beside the seed, and not the seed blob the two reverts
        // would have written.
        let mut want = vec![3u8, 0];
        for (id, name) in [
            (0x4770_00a1u128, "walk"),
            (0x4770_00a2, "run"),
            (0x4770_00a3, "sit"),
        ] {
            want.extend_from_slice(Uuid::from_u128(id).as_bytes());
            want.push(u8::try_from(name.len()).unwrap());
            want.extend_from_slice(name.as_bytes());
        }
        assert_eq!(
            root_stored.raw.sopanims.as_deref(),
            Some(want.as_slice()),
            "the backup chain did not carry the written entry past the seed blob"
        );
        assert_ne!(
            root_stored.raw.sopanims.as_deref(),
            Some(seed_blob.as_slice()),
            "the stored blob is the load-time seed"
        );
        // The reload reads the written list back, the sequence redrawn as
        // the load's own counter does.
        let entries = root_stored.animations.as_deref().expect("the list reloads");
        assert_eq!(
            entries
                .iter()
                .map(|entry| (entry.id.as_u128(), entry.name.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (0x4770_00a1u128, "walk"),
                (0x4770_00a2, "run"),
                (0x4770_00a3, "sit")
            ]
        );
    }

    /// The swap's root part: the uuid `tools/regionstore-oracle/Program.cs`
    /// names `SwapRoot` and seeds, and the fixture's `# linksetdata` section
    /// keys its row by.
    const SWAP_ROOT_UUID: &str = "00000000-0000-0000-0000-00000000075a";

    /// The `prims.linksetdata` cell the pin's own MySQL store path wrote for
    /// the Q668 swap region, at Pin10 `7dbaf74dd6`: 237 bytes, read out of the
    /// container `cargo xtask regionstore mysql-writes` starts and committed as
    /// the root's `linksetdata` cell in
    /// [fixtures/regionstore/object-writes-mysql.txt](../../../fixtures/regionstore/object-writes-mysql.txt).
    /// Three keys the pin's culture-sensitive `SortedList` and Ferroan's
    /// ordinal `BTreeMap` walk alike, one of them protected, one carrying a
    /// value `JavaScriptEncoder.Default` escapes to `\uXXXX`, and the account
    /// `GetCost` (`LinksetData.cs` 440–461) charged: 5+10, 4+15+32 and 5+30,
    /// which is 101 used and 130971 free of the 131072 maximum.
    const PIN_LINKSET_COLUMN: &str = concat!(
        "{\"Data\":{\"alpha\":{\"Password\":\"\",\"Value\":\"swap value\"},",
        "\"beta\":{\"Password\":\"swap pass\",\"Value\":\"protected value\"},",
        "\"gamma\":{\"Password\":\"\",\"Value\":\"h\\u00E9llo w\\u00F6rld \\u2014 \\u65E5\\u672C\\u8A9E \\u0100\"}},",
        "\"BytesFree\":130971,\"BytesUsed\":101}",
    );

    /// A second linkset cell, distinct from [`PIN_LINKSET_COLUMN`], for the
    /// child part of the group the chain test drives. It is
    /// `cases/0/log/5/document` in
    /// [fixtures/linkset-data/cases.json](../../../fixtures/linkset-data/cases.json),
    /// a column the linkset oracle recorded from the pin at Q667, and its
    /// account is the pin's own: key `k` and value `v` are one UTF-8 byte each,
    /// so `GetCost` charges 2 of the 131072 maximum.
    ///
    /// Provenance is not what the child's assertion claims. What it claims is
    /// pass-through — a part that is not the root keeps the cell the load read —
    /// and any distinct non-empty text witnesses that. The recorded document is
    /// used so the cell is one `LinksetStore::from_column` could load, which
    /// is the state the stamp must leave alone, and so a reader can check the
    /// bytes rather than take them on trust.
    const CHILD_COLUMN: &str = "{\"Data\":{\"k\":{\"Password\":\"\",\"Value\":\"v\"}},\"BytesFree\":131070,\"BytesUsed\":2}";

    /// Q668: the column bridge in both directions, on the cell the C# store
    /// wrote, through the production backup enumeration, the real writer and
    /// the real loader (Q440's requirement: a script's write reaches the column
    /// and a restart shows it).
    ///
    /// The seed is the pin's own bytes, so the first half is the read: admitting
    /// the group reads the cell into the overlay where `BuildPrim` reads it
    /// (`MySQLSimulationData.cs` 1286–1290), and the five `llLinksetData*`
    /// figures answer the pin's store rather than a null one. The second half is
    /// the write: `collect_backup` stamps the cell from the overlay the way
    /// `FillPrimCommand` 1765–1771 binds `SerializeLinksetData`, and a write a
    /// script made and then undid leaves the cell byte-identical to the seed —
    /// which is the whole round trip `from_column` into `to_column` measured on
    /// a column neither side recomputed — while a write that stands reaches the
    /// cell and survives the reopen.
    ///
    /// The sibling tests plant their part and their group by hand. This one
    /// drives the real path over the group the store loaded, through the real
    /// writer and the real loader, as
    /// `the_backup_chain_carries_a_stored_write_past_the_seed_blob` does for the
    /// animation list.
    #[tokio::test]
    async fn the_linkset_column_carries_a_script_write_past_the_stored_cell() {
        // The seed is tied to the capture in code and not by reading alone. The
        // fixture's `# linksetdata` section records the swap root's cell as a
        // length and a digest over the bytes the MySQL server stored, and a
        // literal regenerated from Ferroan's own `to_column` would pass every
        // other assertion in this test and fail here. `sha2` is already a
        // dependency of this crate.
        let dump = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/object-writes-mysql.txt"),
        )
        .unwrap();
        let section = dump
            .split("# linksetdata rows: ")
            .nth(1)
            .expect("the MySQL fixture carries no linksetdata section");
        let row = section
            .lines()
            .map(|line| line.split('|').collect::<Vec<&str>>())
            .find(|fields| fields.first().is_some_and(|uuid| *uuid == SWAP_ROOT_UUID));
        let fields = row
            .unwrap_or_else(|| panic!("the linksetdata section holds no row for {SWAP_ROOT_UUID}"));
        assert_eq!(
            fields.len(),
            3,
            "the section's row is not uuid, bytes and sha256"
        );
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(PIN_LINKSET_COLUMN.as_bytes());
        let seed_digest: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            fields[1],
            PIN_LINKSET_COLUMN.len().to_string(),
            "the seed literal is not the length the server stored"
        );
        assert_eq!(
            fields[2], seed_digest,
            "the seed literal is not the cell the MySQL server stored"
        );

        let (dir, pool) = open_copy("linkset-column").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let mut group = groups[0].clone();
        let child_cell = group
            .parts
            .get(1)
            .and_then(|part| part.raw.linkset_data.clone());
        group.parts[0].raw.linkset_data = Some(PIN_LINKSET_COLUMN.to_owned());
        // Measured, not assumed: the persist fixture's child carries no cell —
        // `fixtures/persist/seeded.db` holds two prims and neither has a
        // `linksetdata` — so an assertion against the loaded child would compare
        // `None` with `None`. Giving the child a cell of its own is what makes
        // the preserved case testable at all.
        assert!(
            child_cell.is_none(),
            "the fixture's child grew a cell of its own, so this test no longer \
             distinguishes a preserved cell from an absent one"
        );
        group.parts[1].raw.linkset_data = Some(CHILD_COLUMN.to_owned());
        let scene = admit_loaded(vec![group]);
        let root = scene.groups[0].parts[0].local_id;

        // The read: the overlay holds the pin's store, not a null one.
        assert_eq!(
            scene.linkset_account_for_test(root),
            Some((3, 101, 130_971)),
            "the admitted root's cell did not load as the pin's store"
        );
        assert_eq!(scene.linkset_read(Some(root), "alpha"), "swap value");
        assert_eq!(
            scene.linkset_read(Some(root), "gamma"),
            "h\u{e9}llo w\u{f6}rld \u{2014} \u{65e5}\u{672c}\u{8a9e} \u{0100}",
            "the escaped value did not load as the characters it escapes to"
        );
        // A protected key reads empty against the empty pass the unprotected
        // call supplies (Q440), and the password is still in the store.
        assert_eq!(scene.linkset_read(Some(root), "beta"), "");

        // The write, through the body the frame's binding calls.
        let written = scene.linkset_write(Some(root), "delta", "written by a script");
        assert!(
            written.posted.is_some(),
            "the write was refused with code {}",
            written.code
        );
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        assert_eq!(prepared.batch.save.len(), 1);
        let saved = prepared.batch.save[0].parts[0].raw.linkset_data.clone();
        let saved = saved.expect("the backup carries the root's cell");
        assert!(
            saved.contains("\"delta\":{\"Password\":\"\",\"Value\":\"written by a script\"}"),
            "the script's write is not in the cell: {saved}"
        );
        // The pin's encoder escapes a non-ASCII character as `\uXXXX` with
        // upper-case hex (`JavaScriptEncoder.Default`), and Ferroan's
        // `push_json_string` spells it the same way, so the value survives the
        // re-serialisation as the same six characters rather than as the
        // characters themselves.
        assert!(
            saved.contains("\\u65E5"),
            "the escaped value did not survive the re-serialisation: {saved}"
        );
        // The child's cell is the load's own, byte for byte: the overlay is
        // keyed by the root, as the pin's `SceneObjectGroup.LinksetData`
        // re-reads off the root, so the stamp touches the root's cell and
        // nothing else. Comparing against the bytes planted above rather than
        // against the loaded cell is what tells a preserved cell apart from an
        // absent one, and what reddens a stamp that wrote every part.
        assert_eq!(
            prepared.batch.save[0]
                .parts
                .get(1)
                .and_then(|p| p.raw.linkset_data.as_deref()),
            Some(CHILD_COLUMN),
            "the backup did not carry the child's own cell through unchanged"
        );

        // Undo the write through the production delete, and the cell must come
        // back byte-identical to the pin's: the account is refunded, the three
        // original entries are re-serialised in the order both sides walk, and
        // the escaped value is escaped the same way.
        let deleted = scene.linkset_write(Some(root), "delta", "");
        assert!(
            deleted.posted.is_some(),
            "the delete was refused with code {}",
            deleted.code
        );
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        let restored = prepared.batch.save[0].parts[0]
            .raw
            .linkset_data
            .clone()
            .expect("the backup carries the root's cell");
        assert_eq!(
            restored, PIN_LINKSET_COLUMN,
            "the round trip is not byte-exact"
        );

        // The write that stands, the real writer over the enumeration's output
        // and the real loader over what the writer stored: a restart shows it.
        let written = scene.linkset_write(Some(root), "delta", "written by a script");
        assert!(written.posted.is_some());
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        let stored = reopen_batch(dir.path(), &prepared.batch).await;
        assert_eq!(stored.len(), 1);
        let reloaded = &stored[0].parts[0].raw.linkset_data;
        assert!(
            reloaded
                .as_deref()
                .is_some_and(|text| text.contains("delta")),
            "the written cell did not reach the store: {reloaded:?}"
        );
        let reopened = admit_loaded(vec![stored[0].clone()]);
        let root = reopened.groups[0].parts[0].local_id;
        // `GetCost` charges the key and the value: 5 + 19 onto the 101 the
        // pin's cell carried, leaving 131072 - 125 free.
        assert_eq!(
            reopened.linkset_account_for_test(root),
            Some((4, 125, 131_072 - 125)),
            "the restarted store is not the written one"
        );
        assert_eq!(
            reopened.linkset_read(Some(root), "delta"),
            "written by a script"
        );
        assert_eq!(reopened.linkset_read(Some(root), "alpha"), "swap value");
    }

    /// Q668: a store that holds no keys is the pin's null as far as the column
    /// is concerned, and the bridge has to write it that way or it writes the
    /// document back. `SerializeLinksetData` 60–67 answers null for
    /// `Data.Count <= 0` exactly as it does for a null `Data`, so a root whose
    /// store emptied binds a null parameter on MySQL and an empty string on
    /// PostgreSQL (`PGSQLManager.cs` 269), like a root that never held a store.
    /// Two routes reach that state and this takes both: a cell that loads as an
    /// empty store — `{"Data":{}}`, which `DeserializeLinksetData` 69–115
    /// answers a store for and `payloads::linkset_record` 816–820 answers an
    /// empty entry list for, a shape no writer of the pin produces and a cell
    /// another server wrote can carry — and a store the production write and
    /// the production delete empty. A rule that echoed the loaded text instead
    /// of re-serialising the overlay is green on the test above and red here.
    #[tokio::test]
    async fn an_empty_linkset_store_writes_no_cell() {
        let (dir, pool) = open_copy("linkset-empty").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let mut group = groups[0].clone();
        group.parts[0].raw.linkset_data =
            Some("{\"Data\":{},\"BytesFree\":131072,\"BytesUsed\":0}".to_owned());
        let scene = admit_loaded(vec![group]);
        let root = scene.groups[0].parts[0].local_id;

        // The cell loads as a store that holds nothing, and the account is the
        // document's own rather than a recomputed one.
        assert_eq!(scene.linkset_count_keys(Some(root)), 0);
        assert_eq!(scene.linkset_account_for_test(root), Some((0, 0, 131_072)));

        // A group no script touched is not in a backup at all — `collect_backup`
        // enumerates `runtime.dirty` — so the empty store reaches the cell
        // through the write and the delete, which is the route the pin's own
        // emptying takes. The document the write binds is the shape
        // `PIN_LINKSET_COLUMN` shows the pin's writer binding: the two members
        // in `LinksetDataEntry`'s order and the account in `LinksetData`'s,
        // `GetCost` charging the key's 4 and the value's 8 onto the 0 the
        // document carried.
        let written = scene.linkset_write(Some(root), "solo", "only key");
        assert!(
            written.posted.is_some(),
            "the write was refused with code {}",
            written.code
        );
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        assert_eq!(
            prepared.batch.save[0].parts[0].raw.linkset_data.as_deref(),
            Some(
                "{\"Data\":{\"solo\":{\"Password\":\"\",\"Value\":\"only key\"}},\
                 \"BytesFree\":131060,\"BytesUsed\":12}"
            ),
            "the written cell is not the document the pin's writer binds"
        );
        let deleted = scene.linkset_write(Some(root), "solo", "");
        assert!(
            deleted.posted.is_some(),
            "the delete was refused with code {}",
            deleted.code
        );
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        assert_eq!(
            prepared.batch.save[0].parts[0].raw.linkset_data, None,
            "an emptied store wrote a cell the pin answers null for"
        );

        // And the store itself survives the writer: the cell is absent after
        // the round trip, which is the figure a restart shows.
        let stored = reopen_batch(dir.path(), &prepared.batch).await;
        assert!(stored[0].parts[0].raw.linkset_data.is_none());
    }

    /// Q668: what the backup writes for a cell the overlay did not load. The
    /// pin answers no store for four figures: a `NULL` cell, a whitespace cell,
    /// a document `DeserializeLinksetData` 69–115 catches, and — alone of the
    /// four — a cell past `region.linkset-column-bytes`, which the pin bounds
    /// nothing on and would have read and re-serialised. Three are exercised
    /// here. The whitespace and unparseable cells the pin writes as nothing and
    /// so the backup writes as nothing. The cell past the bound is one of the
    /// figures where the two cannot be equal — the other is a document the pin
    /// parses where `from_column` refuses, recorded in
    /// [docs/found/Q668.md](../../../docs/found/Q668.md) and not closed here,
    /// because closing it would keep a cell the pin answers null for: Ferroan
    /// refuses it and reports,
    /// and a refusal bounds a read and not a keep, so the text the load read
    /// stays rather than being deleted by a bound the pin does not have. The
    /// `NULL` cell is not a case here: it arrives as `None`, has nothing to
    /// keep, and takes the same branch as the two refusals.
    ///
    /// Each case is dirtied by a plain text edit rather than by a linkset write,
    /// because a write creates the store and takes the other branch: the state
    /// this holds is a group whose cell Ferroan cannot read and whose scripts
    /// never touched, backed up because something else edited it.
    #[tokio::test]
    async fn a_cell_ferroan_cannot_load_is_not_deleted_by_the_backup() {
        let (_dir, pool) = open_copy("linkset-unloadable").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;

        // 8 MiB plus one byte, the bound `from_column` measures on the text
        // before it parses.
        let over_bound = "x".repeat(8 * 1024 * 1024 + 1);
        assert!(
            crate::linkset_store::LinksetStore::column_past_bound(&over_bound),
            "the test's cell is not past the bound"
        );

        for (cell, keeps_the_text) in [
            (over_bound.clone(), true),
            ("   ".to_owned(), false),
            ("not a document".to_owned(), false),
        ] {
            let mut group = groups[0].clone();
            group.parts[0].raw.linkset_data = Some(cell.clone());
            let scene = admit_loaded(vec![group]);
            let root = scene.groups[0].parts[0].local_id;
            assert_eq!(
                scene.linkset_account_for_test(root),
                None,
                "the cell loaded as a store, so the case tests nothing"
            );
            assert!(
                scene.set_text(root, Some("renamed".to_owned()), None),
                "the edit did not take, so the group is not in the backup"
            );
            let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
            assert_eq!(prepared.batch.save.len(), 1);
            let saved = prepared.batch.save[0].parts[0].raw.linkset_data.clone();
            if keeps_the_text {
                // The kept cell is the 8 MiB-plus-one string above, so an
                // equality failure would print the whole thing; compare the
                // length and the digest instead.
                assert_eq!(
                    cell_fingerprint(saved.as_deref()),
                    cell_fingerprint(Some(&cell)),
                    "a cell past the bound was deleted by the backup"
                );
            } else {
                assert_eq!(saved, None, "a cell the pin answers null for wrote a cell");
            }
        }
    }

    /// A cell's byte length and SHA-256, so a comparison on a cell at the size
    /// bound reports two short figures rather than the cell.
    fn cell_fingerprint(text: Option<&str>) -> Option<(usize, String)> {
        let text = text?;
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(text.as_bytes());
        Some((
            text.len(),
            hasher
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        ))
    }

    fn forced_policy() -> BackupPolicy {
        BackupPolicy {
            use_backup: true,
            periodic: true,
            every_n_frames: 200,
            min_ticks: 1,
            max_ticks: 1,
        }
    }

    fn admit_loaded(groups: Vec<crate::ObjectGroup>) -> crate::stored_scene::StoredScene {
        let mut next = 10u32;
        crate::stored_scene::StoredScene::admit(
            std::sync::Arc::new(groups),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        )
    }

    async fn reopen_batch(dir: &std::path::Path, batch: &BackupBatch) -> Vec<crate::ObjectGroup> {
        let path = dir.join("store.db");
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str(REGION).unwrap();
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        save_groups(&pool, region, &batch.save).await.unwrap();
        for uuid in &batch.delete {
            remove_group(&pool, region, *uuid).await.unwrap();
        }
        pool.close().await;
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        groups
    }

    #[tokio::test]
    async fn an_extra_physics_block_does_not_delete_the_stored_group() {
        let (dir, pool) = open_copy("extra-physics").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let scene = admit_loaded(groups);
        let id = scene.groups[0].parts[0].local_id;
        scene.apply_flag_edit(&crate::prim_flags::PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: Some(crate::prim_flags::ExtraPhysics {
                shape_type: 0,
                density: 1000.0,
                friction: 0.6,
                restitution: 0.5,
                gravity_multiplier: 1.0,
            }),
        });
        assert!(scene.take_pending_deletes().is_empty());
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        assert!(prepared.batch.delete.is_empty());
        let stored = reopen_batch(dir.path(), &prepared.batch).await;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].parts.len(), 2);
        assert!(
            stored[0]
                .parts
                .iter()
                .all(|part| part.flags & 0x2000_0000 == 0)
        );
    }

    #[tokio::test]
    async fn a_restored_permanent_group_survives_the_writer() {
        let (dir, pool) = open_copy("permanent").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let scene = admit_loaded(groups);
        let id = scene.groups[0].parts[0].local_id;
        let uuid = scene.groups[0].parts[0].uuid;
        scene.apply_flag_edit(&crate::prim_flags::PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        let queued = scene.take_pending_deletes();
        assert_eq!(queued, vec![uuid]);
        scene.restore_deletes(&queued);
        scene.apply_flag_edit(&crate::prim_flags::PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: false,
            phantom: false,
            extra: None,
        });
        assert!(scene.set_text(id, Some("edited root".to_owned()), None));
        scene.restore_deletes(&queued);
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        assert!(!prepared.batch.delete.contains(&uuid));
        assert_eq!(prepared.batch.save[0].parts[0].name, "edited root");
        let stored = reopen_batch(dir.path(), &prepared.batch).await;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].parts.len(), 2);
        assert!(
            stored[0]
                .parts
                .iter()
                .any(|part| part.name == "edited root")
        );
        assert!(
            stored[0]
                .parts
                .iter()
                .all(|part| part.flags & 0x2000_0000 == 0)
        );
    }

    /// Q573: a `SetInertiaData` override survives a full backup cycle. The
    /// set itself does not dirty the group (the pin's probe recorded
    /// `HasGroupChanged` false for every case), so a legitimate edit drags
    /// the value into the backup: the parsed one and the exact cell text the
    /// pin's `ToXml2` recorded. The set addresses a child, and the backup
    /// still carries it on the root's row, as the group-level C# method
    /// stores it on `RootPart`. A negative-mass clear from the root nulls the
    /// stored override; the writer then spells the column empty and the
    /// reload reads it back as no value at all.
    #[tokio::test]
    async fn an_inertia_override_round_trips_and_a_clear_empties_the_column() {
        let (dir, pool) = open_copy("inertia").await;
        let region = Uuid::parse_str(REGION).unwrap();
        let groups = crate::objects::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let scene = admit_loaded(groups);
        let root = scene.groups[0].parts[0].local_id;
        let child = scene.groups[0].parts[1].local_id;
        let fixture: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/regionstore/inertia.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let le = |hex: &str| {
            let bytes: Vec<u8> = (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
                .collect();
            f32::from_bits(u32::from_le_bytes(bytes.try_into().unwrap()))
        };
        let le3 = |values: &serde_json::Value| {
            let array = values.as_array().unwrap();
            [
                le(array[0].as_str().unwrap()),
                le(array[1].as_str().unwrap()),
                le(array[2].as_str().unwrap()),
            ]
        };
        let le4 = |values: &serde_json::Value| {
            let array = values.as_array().unwrap();
            [
                le(array[0].as_str().unwrap()),
                le(array[1].as_str().unwrap()),
                le(array[2].as_str().unwrap()),
                le(array[3].as_str().unwrap()),
            ]
        };
        let row = fixture["sets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|set| set["name"] == "row-values")
            .unwrap();
        let data = crate::PhysicsInertia {
            mass: le(row["input"]["mass"].as_str().unwrap()),
            center: le3(&row["input"]["center"]),
            inertia: le3(&row["input"]["inertia"]),
            rotation: le4(&row["input"]["aux"]),
        };
        // The set addresses a child: the group-level C# method stores on the
        // root's row, so the backup has to carry it there.
        assert!(scene.set_inertia_data(child, &data).is_some());
        assert_eq!(
            scene.changed_ticks_for_test(root),
            0,
            "the set does not dirty"
        );
        // A legitimate edit carries the override into the backup.
        assert!(scene.set_text(root, None, Some("edited".to_owned())));
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        let stored = reopen_batch(dir.path(), &prepared.batch).await;
        assert_eq!(stored.len(), 1);
        let part = &stored[0].parts[0];
        assert_eq!(part.phys_inertia, Some(data.clone()), "the parsed value");
        assert_eq!(
            part.raw.phys_inertia.as_deref(),
            row["store_cell"].as_str(),
            "the cell text is the recorded ToXml2"
        );
        // A clear: negative mass nulls the stored override.
        let cleared = crate::PhysicsInertia {
            mass: -1.0,
            ..data.clone()
        };
        assert!(scene.set_inertia_data(root, &cleared).is_some());
        assert!(scene.set_text(root, None, Some("edited again".to_owned())));
        let prepared = scene.collect_backup(i64::MAX, &forced_policy(), true, true, &mut || 0);
        let stored = reopen_batch(dir.path(), &prepared.batch).await;
        assert_eq!(stored.len(), 1);
        let part = &stored[0].parts[0];
        assert_eq!(part.phys_inertia, None, "the cleared override");
        assert_eq!(
            part.raw.phys_inertia.as_deref(),
            Some(""),
            "the writer spells a null column empty"
        );
    }

    // ---- The autoreturn decision (Q707) ----
    //
    // These unit tests pin the decision's own arms — the threshold straddle,
    // the two match stays, the zero-group escape, the sitter — one at a time,
    // each mutation-checked against the pin's block. The oracle fixture's
    // replay of the whole block follows them, and the sweep that reads the
    // decision frame-side is tested in frame.rs.

    fn autoreturn() -> AutoreturnFacts {
        AutoreturnFacts {
            other_clean_time: 30,
            parcel_owner: Uuid::from_u128(2),
            parcel_group: Uuid::nil(),
            owner: Uuid::from_u128(3),
            group: Uuid::nil(),
            age_ticks: 31 * TICKS_PER_MINUTE,
            sitter: false,
        }
    }

    #[test]
    fn the_stranger_s_old_object_leaves() {
        let facts = autoreturn();
        assert!(autoreturn_eligible(&facts), "31 minutes over a 30 bound");
    }

    #[test]
    fn the_equal_age_stays_and_one_tick_past_leaves() {
        // The pin compares `TotalMinutes > OtherCleanTime`, strictly: the age
        // at exactly the bound stays, and a tick past it leaves.
        let mut facts = autoreturn();
        facts.age_ticks = 30 * TICKS_PER_MINUTE;
        assert!(!autoreturn_eligible(&facts), "the equal age stays");
        facts.age_ticks = 30 * TICKS_PER_MINUTE + 1;
        assert!(autoreturn_eligible(&facts), "one tick past leaves");
        facts.age_ticks = 29 * TICKS_PER_MINUTE + TICKS_PER_MINUTE - 1;
        assert!(!autoreturn_eligible(&facts), "a tick under stays");
    }

    #[test]
    fn the_minutes_to_ticks_scale_is_anchored_outside_the_module() {
        // Every test above builds both sides of the comparison with
        // `TICKS_PER_MINUTE` — the helper's age, the straddle cases below it,
        // the fixture replay's `age_minutes` — so a wrong minutes-to-ticks
        // factor cancels out and leaves all of them green while production ages
        // objects at the wrong rate. The two literals are what reddens it, for
        // the reason `a_region_start_reads_back_on_the_utc_ticks_clock` gives
        // beside `EPOCH_TICKS` and `TICKS_PER_SECOND`: the expected values must
        // come from the reference, not from the module's own constants.
        // `TimeSpan.TicksPerMinute` is 600_000_000 — sixty seconds of
        // `DateTime`'s 10_000_000 ticks.
        assert_eq!(TICKS_PER_MINUTE, 600_000_000);
        assert_eq!(TICKS_PER_MINUTE, 60 * TICKS_PER_SECOND);

        // One straddle case in absolute ticks, so the comparison is pinned and
        // not only the constant: 18_000_000_000 ticks is thirty minutes, the
        // equal age stays as the pin's `>` does, a tick past it leaves, and
        // three minutes stays well under.
        let mut facts = autoreturn();
        facts.age_ticks = 18_000_000_000;
        assert!(!autoreturn_eligible(&facts), "30 minutes is not over 30");
        facts.age_ticks = 18_000_000_001;
        assert!(autoreturn_eligible(&facts), "a tick past thirty minutes");
        facts.age_ticks = 1_800_000_000;
        assert!(!autoreturn_eligible(&facts), "three minutes under thirty");
    }

    #[test]
    fn a_future_rezzed_is_a_negative_age_and_stays() {
        // A clock step back stamps `Rezzed` ahead of `UtcNow`; the pin's
        // TimeSpan reads negative and the bound refuses it.
        let mut facts = autoreturn();
        facts.age_ticks = -TICKS_PER_MINUTE;
        assert!(!autoreturn_eligible(&facts));
    }

    #[test]
    fn the_owner_match_stays() {
        let mut facts = autoreturn();
        facts.owner = facts.parcel_owner;
        assert!(!autoreturn_eligible(&facts), "3256");
        // The parcel owner's own object stays whatever its age and group.
        facts.age_ticks = 10_000 * TICKS_PER_MINUTE;
        facts.group = facts.parcel_group;
        assert!(!autoreturn_eligible(&facts));
    }

    #[test]
    fn the_group_match_on_a_non_zero_parcel_group_stays() {
        let group = Uuid::from_u128(4);
        let mut facts = autoreturn();
        facts.parcel_group = group;
        facts.group = group;
        assert!(!autoreturn_eligible(&facts), "3257-3258");
        // The object's group differing leaves the parcel's group beside it.
        facts.group = Uuid::from_u128(5);
        assert!(autoreturn_eligible(&facts));
    }

    #[test]
    fn the_zero_parcel_group_is_the_escape() {
        // With no group on the land the disjunct at 3258 answers regardless of
        // the object's group: a zero-grouped stranger's object leaves, and so
        // does a group-set one — the pin sends the second home to its owner.
        let mut facts = autoreturn();
        facts.group = Uuid::from_u128(4);
        assert!(autoreturn_eligible(&facts), "parcel group zero, object set");
        facts.owner = facts.parcel_owner;
        assert!(!autoreturn_eligible(&facts), "the owner still stays");
    }

    #[test]
    fn the_zero_clean_time_turns_the_block_off() {
        let mut facts = autoreturn();
        facts.other_clean_time = 0;
        assert!(!autoreturn_eligible(&facts), "3253-3254");
        // The gate is `!= 0`, not a positivity test: the pin compares the age
        // against the stored value as it stands, negative bound included.
        facts.other_clean_time = -5;
        facts.age_ticks = TICKS_PER_MINUTE;
        assert!(autoreturn_eligible(&facts), "1 > -5 minutes");
        facts.age_ticks = 0;
        assert!(autoreturn_eligible(&facts), "0 > -5 minutes");
        // A negative age under the bound stays, as the pin's comparison reads:
        // -10 minutes is not greater than -5.
        facts.age_ticks = -10 * TICKS_PER_MINUTE;
        assert!(!autoreturn_eligible(&facts), "-10 > -5 is false");
    }

    #[test]
    fn the_sitter_keeps_and_the_boundary_of_the_gate_holds() {
        let mut facts = autoreturn();
        facts.sitter = true;
        assert!(!autoreturn_eligible(&facts), "3266-3275");
        // The sitter is read inside the age gate at the pin; an unaged object
        // with a sitter stays for the age alone, and the two answers agree.
        facts.age_ticks = 0;
        assert!(!autoreturn_eligible(&facts));
    }

    // ---- The autoreturn fixture replay (Q707) ----
    //
    // [tools/autoreturn-oracle](../../../../tools/autoreturn-oracle/README.md)
    // runs the pin's own `Backup(false)` over a real scene per case and
    // records the `DeRezObjects` call the autoreturn block makes (3281-3282)
    // plus the `AddReturn` entries it leaves in `m_returns` (2255-2275, read
    // out before the module-less drain clears them). The replay runs every
    // case through the guards the block reads ahead of the decision and
    // [`autoreturn_eligible`], and each leaving box's return target through
    // [`crate::take::plan_bundles`]'s `Return` arms — the same code the
    // frame's take queue runs — so the guards, the decision and the target
    // are all Ferroan's own code, each compared against the pin's recording.

    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        input: Input,
        expected: Expected,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Input {
        name: String,
        other_clean_time: i32,
        land_owner: String,
        land_has_group: bool,
        objects: Vec<ObjectSpec>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ObjectSpec {
        tag: String,
        owner: String,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        last_owner: Option<String>,
        age_minutes: f64,
        #[serde(default)]
        temporary: bool,
        #[serde(default)]
        attachment: bool,
        #[serde(default)]
        off_parcel: bool,
        #[serde(default)]
        sitter: Option<String>,
    }

    #[derive(Deserialize)]
    struct Expected {
        derez: Vec<RecordedCall>,
        returns: Vec<RecordedReturn>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RecordedCall {
        client_null: bool,
        tags: Vec<String>,
        group_id: String,
        action: String,
        destination_id: String,
        add_to_returns: bool,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RecordedReturn {
        agent: String,
        count: i32,
        object_name: String,
        location: String,
        reason: String,
    }

    /// The fixture's identity uuids, the same constants the oracle writes.
    fn fixture_identity(tag: &str) -> Uuid {
        match tag {
            "agent" => fixture_uuid(1),
            "landOwner" => fixture_uuid(2),
            "stranger" => fixture_uuid(3),
            "group" => fixture_uuid(4),
            "other" => fixture_uuid(5),
            "zero" => Uuid::nil(),
            other => panic!("the fixture names an unknown identity {other}"),
        }
    }

    /// One of the fixture's uuids in its `00000000-0000-4000-8000-…` block.
    fn fixture_uuid(low: u128) -> Uuid {
        Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 | low)
    }

    #[test]
    fn the_autoreturn_fixture_replays_the_pins_block() {
        let fixture: Fixture = serde_json::from_str(include_str!(
            "../../../fixtures/autoreturn/observations.json"
        ))
        .unwrap();
        assert_eq!(fixture.cases.len(), 18);
        let zero = Uuid::nil().to_string();
        for case in &fixture.cases {
            let name = &case.input.name;
            let input = &case.input;
            // The guards the block reads before the parcel: a temporary
            // object stays (3238), an attachment never subscribes at all
            // (2360-2362), and a box over no land finds no parcel
            // (3250-3255). The fixture's attachment case records the
            // refusal's result, which is the same leave set.
            let mut leaving: Vec<&ObjectSpec> = Vec::new();
            for object in &input.objects {
                if object.temporary || object.attachment || object.off_parcel {
                    continue;
                }
                let facts = AutoreturnFacts {
                    other_clean_time: input.other_clean_time,
                    parcel_owner: fixture_identity(&input.land_owner),
                    parcel_group: if input.land_has_group {
                        fixture_identity("group")
                    } else {
                        Uuid::nil()
                    },
                    owner: fixture_identity(&object.owner),
                    group: fixture_identity(object.group.as_deref().unwrap_or("zero")),
                    // The age in the tick clock the `Rezzed` stamps read.
                    // The half-minute straddle values are exact: a `.5`
                    // minute is 3e8 ticks, well under the f64 integer range.
                    age_ticks: (object.age_minutes * TICKS_PER_MINUTE as f64) as i64,
                    // The sitter loop's three kinds: a live user keeps the
                    // object, an NPC ("do not respect npcs", 3268) and a
                    // deleted presence (3270) do not.
                    sitter: object.sitter.as_deref() == Some("user"),
                };
                if autoreturn_eligible(&facts) {
                    leaving.push(object);
                }
            }
            // The leave set and the call shape: one call per leaving box,
            // nobody as the agent, the two zero uuids, `Return`, and the
            // returns flag false (3281-3282). The recording canonicalizes the
            // tags sorted, so both sides sort before comparing.
            let mut recorded_tags: Vec<String> = case
                .expected
                .derez
                .iter()
                .flat_map(|call| call.tags.iter().cloned())
                .collect();
            let mut ferroan_tags: Vec<String> =
                leaving.iter().map(|object| object.tag.clone()).collect();
            recorded_tags.sort();
            ferroan_tags.sort();
            assert_eq!(
                recorded_tags, ferroan_tags,
                "case {name}: the leaving set must be the recorded calls"
            );
            for call in &case.expected.derez {
                assert!(call.client_null, "case {name}: the null-client route");
                assert_eq!(call.tags.len(), 1, "case {name}: one box per call");
                assert_eq!(call.action, "Return", "case {name}: the action");
                assert_eq!(call.group_id, zero, "case {name}: the zero group");
                assert_eq!(
                    call.destination_id, zero,
                    "case {name}: the zero destination"
                );
                assert!(!call.add_to_returns, "case {name}: the returns flag");
            }
            // Each leaving box's target through the real planner: the
            // `Return` arms carry the block's ternary (3280) — the owner,
            // or the last owner of a group-deeded object — and the merged
            // record entries the pin's `AddReturn` leaves (2255-2275): one
            // per agent, `count` the boxes, the first box's name in input
            // order, the parcel position every on-parcel box carries, and
            // the block's reason.
            let mut entries: Vec<(String, i32, String)> = Vec::new();
            for object in &leaving {
                let mut part = crate::xml::blank_part();
                part.name = object.tag.clone();
                part.owner_id = fixture_identity(&object.owner);
                part.group_id = fixture_identity(object.group.as_deref().unwrap_or("zero"));
                part.last_owner_id =
                    fixture_identity(object.last_owner.as_deref().unwrap_or("zero"));
                let bundles = crate::take::plan_bundles(
                    Uuid::nil(),
                    crate::take::DerezAction::Return,
                    Uuid::nil(),
                    vec![crate::ObjectGroup {
                        from_item_id: Uuid::nil(),
                        rez_parameter: None,
                        parts: vec![part],
                    }],
                    false,
                    None,
                );
                assert_eq!(bundles.len(), 1, "case {name}: box {}", object.tag);
                let target = bundles[0].item_owner.to_string();
                match entries.iter_mut().find(|(agent, _, _)| *agent == target) {
                    Some((_, count, _)) => *count += 1,
                    None => entries.push((target, 1, object.tag.clone())),
                }
            }
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            assert_eq!(
                case.expected.returns.len(),
                entries.len(),
                "case {name}: one record entry per agent"
            );
            for (entry, recorded) in entries.iter().zip(&case.expected.returns) {
                assert_eq!(&recorded.agent, &entry.0, "case {name}: the agent");
                assert_eq!(recorded.count, entry.1, "case {name}: the count");
                assert_eq!(
                    recorded.object_name, entry.2,
                    "case {name}: the first box's name"
                );
                // Every on-parcel box stands at the fixture's one position.
                assert_eq!(recorded.location, "32, 40, 22", "case {name}: the position");
                assert_eq!(recorded.reason, "parcel autoreturn", "case {name}");
            }
        }
    }
}

/// The live-server witness for [`write_backup_batch`]'s MySQL and PostgreSQL
/// arms, and the reason it exists is the gap the SQLite arm's own witness
/// leaves: a batch that is one transaction per backend is three bodies, and
/// only one of them is proved here.
///
/// Each test skips with a printed reason when its URL variable is unset, as the
/// repository's other server-backed tests do. CI's `checks-linux` job sets both
/// (`.github/workflows/ci.yml` 119–120) after loading
/// `fixtures/db/mysql/schema.sql` and `fixtures/db/postgres/schema.sql` into its
/// service containers (166, 175–176) and before the `cargo xtask check` that
/// runs this crate's tests (193), so they run there and not only on a host that
/// provisioned a server by hand. **The citation is by line because the diff that
/// adds these tests names no workflow**, and a reader of this file alone cannot
/// check the claim: without it the two arms look like guards that skip forever,
/// which is the opposite of what they are.
///
/// The groups are the committed object fixture's own, read through the SQLite
/// arm and written to the live server, so no test hand-builds an `ObjectGroup`
/// whose fields could drift from the writer's. What refuses the delete differs
/// per server, and each test's own doc says why: PostgreSQL gets a `BEFORE
/// DELETE` trigger on `prims` scoped by `SceneGroupID`, MySQL a foreign key from
/// a guard table, because creating a trigger there needs a privilege the CI
/// service user does not hold. Either way the refusal lands on the third
/// statement of `remove_group_in`, after the saves are written and inside the
/// batch's one transaction. Each witness reads the store back, removes what it
/// created, and only then asserts, so a failed assertion does not leave the
/// server altered for the next test.
#[cfg(test)]
mod backup_batch_live {
    use super::{BackupBatch, ObjectGroup, Pool, Uuid, uuid_text, write_backup_batch};

    /// The region the committed object fixture stores its groups under.
    fn region() -> Uuid {
        Uuid::parse_str("11111111-1111-1111-1111-111111111111").expect("a valid uuid")
    }

    /// The name the witness writes over a seeded group's root, distinct from
    /// every name the fixture holds so the assertion cannot pass by accident.
    const EDITED: &str = "edited by the batch witness";

    fn live_url(variable: &str) -> Option<String> {
        let url = std::env::var(variable).ok()?;
        if url.is_empty() {
            return None;
        }
        Some(url)
    }

    /// A pool for one of the two live servers. The URL variable holds a sqlx
    /// URL, which `Pool::open`'s ADO-style key parser does not take.
    async fn live_pool(variable: &str) -> Pool {
        let url = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is unset"));
        let pool = Pool::connect_sqlx_url(&url)
            .await
            .unwrap_or_else(|error| panic!("{variable} connect: {error}"));
        pool.require_stores(&["RegionStore"])
            .await
            .unwrap_or_else(|error| panic!("{variable} RegionStore schema: {error}"));
        pool
    }

    /// The fixture's groups, in the order it stores them. The two tests below
    /// take the first two: one each removes, and one to save or to edit.
    async fn fixture_groups() -> Vec<ObjectGroup> {
        let dir = ferroan_testkit::TempDir::new("ferroan-scene-backup-batch-live");
        let path = dir.path().join("OpenSim.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/objects.db");
        std::fs::copy(&fixture, &path)
            .unwrap_or_else(|error| panic!("copy {}: {error}", fixture.display()));
        let connection = format!("Data Source={};Version=3", path.display());
        let groups = crate::objects::open_objects(
            &connection,
            region(),
            crate::objects::ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap_or_else(|error| panic!("read the object fixture: {error}"));
        assert!(
            groups.len() >= 2,
            "the fixture needs two groups, to save one and refuse the other"
        );
        groups
    }

    /// A batch whose delete the server refuses must leave the saves of the same
    /// batch unwritten. This is the MySQL arm.
    ///
    /// Red with the arm's transaction split in two — `save_groups_in` committed
    /// before `remove_group_in` ran — because then the saved group's rows are in
    /// the store afterwards and the store holds a half-written batch.
    ///
    /// The refusal is a foreign key from a guard table this test owns, and not
    /// the `BEFORE DELETE` trigger the other two witnesses use. The reason is
    /// privileges, not taste, and it is measured rather than assumed. MySQL
    /// refuses `CREATE TRIGGER` through the prepared-statement protocol
    /// (`ERROR 1295 (HY000): This command is not supported in the prepared
    /// statement protocol yet`), which is what `sqlx::query` sends, so the DDL
    /// has to go through `raw_sql`; and with binary logging on — which the
    /// `mysql:8.4` image ships on, CI's service container included — creating a
    /// trigger needs the SUPER privilege, which the `ferroan` user that a CI job
    /// grants database-level rights only does not have (`ERROR 1419 (HY000)`). A
    /// trigger would therefore redden or silently skip the one job that could
    /// run it. A foreign key needs no such privilege: `CREATE`, `REFERENCES`,
    /// `INSERT` and `DELETE` on the database are enough, so this runs where CI
    /// runs, and `ON DELETE RESTRICT` refuses exactly the row the guard names.
    ///
    /// The batch saves a group the store does not hold, so the save half writes
    /// with `REPLACE INTO prims` as an insert rather than a replace. The control
    /// below proves that the guard cannot be what fails the saves: it saves the
    /// same group with the guard in place and requires success. The PostgreSQL
    /// arm has no privilege constraint and witnesses the stronger shape, an
    /// existing row's edit rolled back.
    #[tokio::test]
    async fn a_mysql_batch_whose_delete_is_refused_writes_no_saves_either() {
        if live_url("FERROAN_MYSQL_URL").is_none() {
            eprintln!("FERROAN_MYSQL_URL is unset; the MySQL backup-batch witness was not run");
            return;
        }
        let pool = live_pool("FERROAN_MYSQL_URL").await;
        let mysql = pool.mysql().cloned().expect("a MySQL pool");
        let region = region();
        let groups = fixture_groups().await;
        let removed = groups[0].clone();
        let saved = groups[1].clone();
        let removed_id = uuid_text(removed.parts[0].uuid);
        let saved_id = uuid_text(saved.parts[0].uuid);

        // Only the group the batch removes is in the store, so the group it
        // saves is a fresh insert and not a replace.
        super::save_groups(&pool, region, std::slice::from_ref(&removed))
            .await
            .unwrap_or_else(|error| panic!("seed the removed group: {error}"));

        // DDL goes through `raw_sql` for the reason the doc above states, and
        // `raw_sql` takes several statements at once, so a leftover guard table
        // from an earlier run that panicked before its cleanup cannot stop this
        // one. The column's charset and collation are `prims.UUID`'s exactly: an
        // FK whose sides differ answers `ERROR 3780` and the guard is not built.
        sqlx::raw_sql(
            "DROP TABLE IF EXISTS q805_batch_guard; \
             CREATE TABLE q805_batch_guard ( \
               prim CHAR(36) CHARACTER SET latin1 COLLATE latin1_swedish_ci NOT NULL, \
               CONSTRAINT q805_batch_guard_fk FOREIGN KEY (prim) REFERENCES prims(UUID) \
                 ON DELETE RESTRICT) ENGINE=InnoDB",
        )
        .execute(&mysql)
        .await
        .unwrap_or_else(|error| panic!("create the guard table: {error}"));
        sqlx::query(&format!(
            "INSERT INTO q805_batch_guard (prim) VALUES ('{removed_id}')"
        ))
        .execute(&mysql)
        .await
        .unwrap_or_else(|error| panic!("insert the guard row: {error}"));

        let batch = BackupBatch {
            save: vec![saved.clone()],
            delete: vec![removed.parts[0].uuid],
        };
        let error = write_backup_batch(&pool, region, &batch)
            .await
            .expect_err("the guarded delete must fail the batch");
        assert!(
            error.to_string().contains("foreign key"),
            "the batch failed for a reason other than the guarded delete: {error}"
        );

        let saved_rows: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM prims WHERE SceneGroupID = '{saved_id}'"
        ))
        .fetch_one(&mysql)
        .await
        .unwrap_or_else(|error| panic!("count the saved group's rows: {error}"));
        let survivors: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM prims WHERE SceneGroupID = '{removed_id}'"
        ))
        .fetch_one(&mysql)
        .await
        .unwrap_or_else(|error| panic!("count the removed group's rows: {error}"));

        // The control against vacuity: this save has the same shape as the
        // batch's and succeeds with the guard in place, so the failure above
        // came from the delete and not from the saves.
        super::save_groups(&pool, region, std::slice::from_ref(&saved))
            .await
            .unwrap_or_else(|error| {
                panic!(
                    "the save half failed while the guard was in place, so the \
                 guard refuses a save and this witness proves nothing: {error}"
                )
            });

        leave_nothing_behind_mysql(&mysql, &removed_id, &saved_id).await;

        assert_eq!(
            saved_rows, 0,
            "the batch's save half committed before the refused delete, so the \
             store holds a half-written batch"
        );
        assert!(survivors > 0, "the refused delete removed the group anyway");
    }

    /// The same witness against the PostgreSQL arm.
    #[tokio::test]
    async fn a_postgres_batch_whose_delete_is_refused_writes_no_saves_either() {
        if live_url("FERROAN_POSTGRES_URL").is_none() {
            eprintln!(
                "FERROAN_POSTGRES_URL is unset; the PostgreSQL backup-batch witness was not run"
            );
            return;
        }
        let pool = live_pool("FERROAN_POSTGRES_URL").await;
        let postgres = pool.postgres().cloned().expect("a PostgreSQL pool");
        let region = region();
        let groups = fixture_groups().await;
        let (removed, edited) = (groups[0].clone(), groups[1].clone());
        let removed_id = uuid_text(removed.parts[0].uuid);
        let edited_root = uuid_text(edited.parts[0].uuid);
        let seeded_name = edited.parts[0].name.clone();
        let mut edited_later = edited.clone();
        edited_later.parts[0].name = EDITED.to_owned();

        super::save_groups(&pool, region, &[removed, edited])
            .await
            .unwrap_or_else(|error| panic!("seed the two groups: {error}"));

        sqlx::query(
            "CREATE FUNCTION q805_refuse_group_delete() RETURNS trigger \
             LANGUAGE plpgsql AS $fn$ BEGIN \
             RAISE EXCEPTION 'refused by the witness'; END $fn$",
        )
        .execute(&postgres)
        .await
        .unwrap_or_else(|error| panic!("create the refusal function: {error}"));
        sqlx::query(&format!(
            "CREATE TRIGGER q805_refuse_group_delete BEFORE DELETE ON prims \
             FOR EACH ROW WHEN (OLD.\"SceneGroupID\" = '{removed_id}'::uuid) \
             EXECUTE FUNCTION q805_refuse_group_delete()"
        ))
        .execute(&postgres)
        .await
        .unwrap_or_else(|error| panic!("create the refusal trigger: {error}"));

        let batch = BackupBatch {
            save: vec![edited_later],
            delete: vec![Uuid::parse_str(&removed_id).expect("a valid uuid")],
        };
        let error = write_backup_batch(&pool, region, &batch)
            .await
            .expect_err("the refused delete must fail the batch");
        assert!(
            error.to_string().contains("refused"),
            "the batch failed for a reason other than the refused delete: {error}"
        );

        let name: Option<String> = sqlx::query_scalar(&format!(
            "SELECT \"Name\" FROM prims WHERE \"UUID\" = '{edited_root}'::uuid"
        ))
        .fetch_optional(&postgres)
        .await
        .unwrap_or_else(|error| panic!("read the edited root back: {error}"));
        let survivors: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM prims WHERE \"SceneGroupID\" = '{removed_id}'::uuid"
        ))
        .fetch_one(&postgres)
        .await
        .unwrap_or_else(|error| panic!("count the removed group's roots: {error}"));

        leave_nothing_behind_postgres(&postgres, &removed_id, &edited_root).await;

        assert_eq!(
            name.as_deref(),
            Some(seeded_name.as_str()),
            "the batch's save half committed before the refused delete, so the \
             store holds a half-written batch"
        );
        assert!(survivors > 0, "the refused delete removed the group anyway");
    }

    /// The MySQL arm's cleanup: the trigger and the two seeded groups' rows, in
    /// the order `persist_mysql::remove_group_in` deletes them so no subquery
    /// outlives the table it reads. The server is left as found.
    async fn leave_nothing_behind_mysql(mysql: &sqlx::MySqlPool, removed: &str, edited: &str) {
        // The guard table is DDL, so it goes raw for the reason the witness
        // above states. It is dropped first: until it is, the rows below cannot
        // be deleted, because the guard is what refuses them.
        sqlx::raw_sql("DROP TABLE IF EXISTS q805_batch_guard")
            .execute(mysql)
            .await
            .unwrap_or_else(|error| panic!("drop the guard table: {error}"));
        let statements = [
            format!(
                "DELETE FROM primitems WHERE primID IN \
                 (SELECT UUID FROM prims WHERE SceneGroupID IN ('{removed}', '{edited}'))"
            ),
            format!(
                "DELETE FROM primshapes WHERE UUID IN \
                 (SELECT UUID FROM prims WHERE SceneGroupID IN ('{removed}', '{edited}'))"
            ),
            format!("DELETE FROM prims WHERE SceneGroupID IN ('{removed}', '{edited}')"),
        ];
        for statement in &statements {
            sqlx::query(statement)
                .execute(mysql)
                .await
                .unwrap_or_else(|error| panic!("clean up after the MySQL witness: {error}"));
        }
    }

    /// The PostgreSQL arm's cleanup, in the order
    /// `persist_pgsql::remove_group_in` deletes them.
    async fn leave_nothing_behind_postgres(postgres: &sqlx::PgPool, removed: &str, edited: &str) {
        let statements = [
            "DROP TRIGGER IF EXISTS q805_refuse_group_delete ON prims".to_owned(),
            "DROP FUNCTION IF EXISTS q805_refuse_group_delete()".to_owned(),
            format!(
                "DELETE FROM PRIMITEMS WHERE \"primID\" in \
                 (SELECT \"UUID\" FROM PRIMS WHERE \"SceneGroupID\" in ('{removed}'::uuid, '{edited}'::uuid))"
            ),
            format!(
                "DELETE FROM PRIMSHAPES WHERE \"UUID\" in \
                 (SELECT \"UUID\" FROM PRIMS WHERE \"SceneGroupID\" in ('{removed}'::uuid, '{edited}'::uuid))"
            ),
            format!(
                "DELETE FROM PRIMS WHERE \"SceneGroupID\" in ('{removed}'::uuid, '{edited}'::uuid)"
            ),
        ];
        for statement in &statements {
            sqlx::query(statement)
                .execute(postgres)
                .await
                .unwrap_or_else(|error| panic!("clean up after the PostgreSQL witness: {error}"));
        }
    }
}
