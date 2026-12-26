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
//   Source/OpenSim.Data.MySQL/MySQLSimulationData.cs
//     (StoreObject, RemoveObject, StoreLandObject, FillPrimCommand,
//      FillShapeCommand, FillItemCommand, FillLandCommand, StorePrimInventory)
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Those store functions are unchanged at
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a;
// every Pin9-to-Pin10 hunk in MySQLSimulationData.cs is on the load side.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! MySQL backup of one region's prims and its default parcel (P2.9b, D38).
//!
//! [`save_groups`] is `StoreObject` plus each part's `StorePrimInventory`
//! replacement, in one transaction: `REPLACE INTO prims` and
//! `REPLACE INTO primshapes` per part with `FillPrimCommand`'s and
//! `FillShapeCommand`'s values, then `delete from primitems where primID = ?`
//! and one `insert into primitems` per item with `FillItemCommand`'s values.
//! The pin's `StoreObject` writes no item rows and never deletes by UUID; the
//! `REPLACE` is the pin's own upsert, and the item replacement is the pin's
//! `StorePrimInventory` SQL, which the backup pass reaches through
//! `SceneObjectPartInventory.ProcessInventoryBackup`. A part that left the
//! group keeps its old rows until [`remove_group`], as on SQLite
//! (docs/found/Q74.md).
//!
//! The columns MySQL writes are not SQLite's. `TextureAnimation` and
//! `ParticleSystem` are raw blobs here where the SQLite store base64-encodes
//! them; `SaleType`, `ClickAction` and `Material` take the pin's unchecked
//! `sbyte` cast; `AllowUnsit` and `ScriptedSitOnly` are written, where the
//! SQLite insert leaves the schema default; and `VolumeDetect`, `OmegaX`,
//! `OmegaY` and `OmegaZ` are in no statement, so they keep the schema default
//! exactly as a pin backup leaves them. `LoopedSound` follows
//! `SoundFlags & 1`, not the stored id.
//!
//! [`remove_group`] is `RemoveObject`: the pin selects the group's prim UUIDs
//! with no region predicate, returns when there are none, deletes the prims,
//! then the shapes and items by an interpolated `IN` list. The three deletes
//! here run as subqueries in the opposite order — items, shapes, prims — which
//! reaches the same rows (an empty prim set deletes nothing on either side)
//! and bounds nothing on the client; Ferroan's one transaction (D72) makes a
//! mid-way failure whole instead of leaving the prims deleted.
//!
//! [`store_default_parcel_if_absent`] is `StoreLandObject` for the default
//! whole-region parcel only, and only when the region has no land row: the
//! pin's `REPLACE INTO land` with `FillLandCommand`'s values for the fixture
//! `LandData`, no `landaccesslist` rows (P2.9a's rule; non-default parcels and
//! access lists are P2.0e4.w1). The MySQL column is `Description` where the
//! SQLite table's is `Desc`, `IsGroupOwned` is a flag rather than the text
//! `"False"`, and `MediaSize` is the pin's `CONCAT(MediaWidth, ',',
//! MediaHeight)` of the two zeros.

use ferroan_db::Pool;
use uuid::Uuid;

use crate::error::ObjectError;
use crate::objects::{InventoryItem, ObjectGroup, ObjectPart};
use crate::persist::{
    DEFAULT_BITMAP_LEN, DEFAULT_PARCEL_AREA, DEFAULT_PARCEL_FLAGS, DEFAULT_PARCEL_LANDING_TYPE,
    DEFAULT_PARCEL_MEDIA_TYPE, DEFAULT_PARCEL_NAME, DefaultParcel, StoredLand, bit, channel,
    explicit_sit, looped_sound, uuid_text,
};

/// `StoreObject`'s `replace into prims` (103 columns, the pin's order).
/// `VolumeDetect`, `OmegaX`, `OmegaY` and `OmegaZ` are not in it and keep the
/// schema default, as they do in a pin backup.
const MYSQL_REPLACE_PRIMS: &str = "REPLACE INTO prims (\
UUID, CreationDate, Name, Text, Description, SitName, TouchName, ObjectFlags, \
OwnerMask, NextOwnerMask, GroupMask, EveryoneMask, BaseMask, \
PositionX, PositionY, PositionZ, GroupPositionX, GroupPositionY, GroupPositionZ, \
VelocityX, VelocityY, VelocityZ, AngularVelocityX, AngularVelocityY, AngularVelocityZ, \
AccelerationX, AccelerationY, AccelerationZ, standtargetx, standtargety, standtargetz, \
RotationX, RotationY, RotationZ, RotationW, SitTargetOffsetX, SitTargetOffsetY, SitTargetOffsetZ, \
SitTargetOrientW, SitTargetOrientX, SitTargetOrientY, SitTargetOrientZ, RegionUUID, CreatorID, \
OwnerID, GroupID, LastOwnerID, RezzerID, SceneGroupID, PayPrice, PayButton1, PayButton2, PayButton3, \
PayButton4, LoopedSound, LoopedSoundGain, TextureAnimation, CameraEyeOffsetX, CameraEyeOffsetY, \
CameraEyeOffsetZ, CameraAtOffsetX, CameraAtOffsetY, CameraAtOffsetZ, ForceMouselook, ScriptAccessPin, \
AllowedDrop, DieAtEdge, SalePrice, SaleType, ColorR, ColorG, ColorB, ColorA, ParticleSystem, ClickAction, \
Material, CollisionSound, CollisionSoundVolume, PassTouches, PassCollisions, LinkNumber, MediaURL, KeyframeMotion, \
AttachedPosX, AttachedPosY, AttachedPosZ, PhysicsShapeType, Density, GravityModifier, Friction, Restitution, \
Vehicle, PhysInertia, DynAttrs, RotationAxisLocks, sopanims, sitactrange, pseudocrc, linksetdata, AllowUnsit, \
ScriptedSitOnly, StartStr, SitTargetActive) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?)";

/// `StoreObject`'s `replace into primshapes` (30 columns, the pin's order).
/// `Shape` is the pin's literal `0`, the box enum value.
const MYSQL_REPLACE_PRIMSHAPES: &str = "REPLACE INTO primshapes (\
UUID, Shape, ScaleX, ScaleY, ScaleZ, PCode, PathBegin, PathEnd, PathScaleX, PathScaleY, \
PathShearX, PathShearY, PathSkew, PathCurve, PathRadiusOffset, PathRevolutions, PathTaperX, \
PathTaperY, PathTwist, PathTwistBegin, ProfileBegin, ProfileEnd, ProfileCurve, ProfileHollow, Texture, \
ExtraParams, State, LastAttachPoint, Media, MatOvrd) VALUES (?, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// `StorePrimInventory`'s insert (20 columns, the pin's order), after its
/// `delete from primitems where primID = ?`.
const MYSQL_INSERT_PRIMITEMS: &str = "INSERT INTO primitems (\
invType, assetType, name, description, creationDate, nextPermissions, currentPermissions, \
basePermissions, everyonePermissions, groupPermissions, flags, itemID, primID, assetID, \
parentFolderID, creatorID, ownerID, groupID, lastOwnerID, experienceID) VALUES (?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// `StoreLandObject`'s `replace into land` (44 columns, the pin's order). The
/// pin's `CONCAT(?MediaWidth, ',', ?MediaHeight)` cell is the fixture's
/// `"0,0"`; the two zeros are the `LandData` defaults it concatenates.
const MYSQL_REPLACE_LAND: &str = "REPLACE INTO land (\
UUID, RegionUUID, LocalLandID, Bitmap, Name, Description, OwnerUUID, IsGroupOwned, Area, AuctionID, \
Category, ClaimDate, ClaimPrice, GroupUUID, SalePrice, LandStatus, LandFlags, LandingType, \
MediaAutoScale, MediaTextureUUID, MediaURL, MusicURL, PassHours, PassPrice, SnapshotUUID, \
UserLocationX, UserLocationY, UserLocationZ, UserLookAtX, UserLookAtY, UserLookAtZ, AuthbuyerID, \
OtherCleanTime, Dwell, MediaType, MediaDescription, MediaSize, MediaLoop, ObscureMusic, ObscureMedia, \
SeeAVs, AnyAVSounds, GroupAVSounds, environment) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// The fixture parcel's `MediaSize`, which this statement writes as one cell.
/// The name, media type and landing type are the shared fixture values in
/// [`crate::persist`]; PostgreSQL builds its `MediaSize` from the two widths
/// inside its own statement, so it needs no cell of its own.
const DEFAULT_PARCEL_MEDIA_SIZE: &str = "0,0";

/// `StoreLandObject`'s access delete (818): `delete from landaccesslist where
/// LandUUID = ?UUID`. Every entry of the parcel's list is then re-inserted,
/// with no deduplication — SQLite's `HashSet` at 1114-1118 has no counterpart
/// here, so a list that names one avatar twice with the same flags writes two
/// rows on this backend and three-column SQLite writes one.
const MYSQL_DELETE_LAND_ACCESS: &str = "DELETE FROM landaccesslist WHERE LandUUID = ?";

/// `StoreLandObject`'s access insert (823-825): four columns, where SQLite's
/// `landaccesslist` has three. MySQL's table carries `Expires int(11) NOT NULL
/// DEFAULT '0'` (`RegionStore.migrations` 209-214) and `FillLandAccessCommand`
/// (1956-1963) writes it, so the load reads it back (1900-1907). The pin binds
/// `entry.Expires.ToString()`, a string MySQL coerces into the integer column;
/// this binds the same integer, which is what the column holds either way.
const MYSQL_INSERT_LAND_ACCESS: &str =
    "INSERT INTO landaccesslist (LandUUID, AccessUUID, Flags, Expires) VALUES (?, ?, ?, ?)";

/// `RemoveLandObject`'s only statement (769): `delete from land where UUID
/// = ?UUID`. **This backend's removal does not touch `landaccesslist`** — the
/// pin has no second delete here, on SQLite (1055-1064) or PostgreSQL (879-886)
/// — so a removed parcel's access rows stand behind it as orphans on MySQL and
/// on no other backend. They are loadable: `LoadLandObjects` (1008-1053) reads
/// the region's `land` rows and then access rows only for a parcel that is
/// there, so an orphan is never returned, and the next `StoreLandObject` for
/// that id deletes it at 818. The orphan is recorded in
/// [docs/found/Q224.md](../../../docs/found/Q224.md) rather than cleaned up,
/// because cleaning it would change the rows this backend leaves behind.
const MYSQL_DELETE_LAND: &str = "DELETE FROM land WHERE UUID = ?";

/// `unchecked((sbyte)(value))`, the pin's cast of `ObjectSaleType`,
/// `ClickAction` and `Material` into their `tinyint` columns.
fn sbyte(value: u8) -> i64 {
    i64::from(value as i8)
}

/// [`crate::persist::save_groups`] on a MySQL pool: one transaction holding
/// every group's `REPLACE INTO prims`, `REPLACE INTO primshapes` and item
/// replacement, in the batch's order. The batch counts are checked before the
/// dispatcher calls this, as on SQLite.
pub(crate) async fn save_groups(
    pool: &Pool,
    region: Uuid,
    groups: &[ObjectGroup],
) -> Result<(), ObjectError> {
    let Some(mysql) = pool.mysql() else {
        return Err(ObjectError::Store("connection is not MySQL".to_owned()));
    };
    let mut tx = mysql.begin().await.map_err(store)?;
    save_groups_in(&mut tx, region, groups).await?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// [`save_groups`]'s writes over a transaction the caller opens and commits, so
/// [`crate::write_backup_batch`] can run a batch's saves and removes in one.
pub(crate) async fn save_groups_in(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    region: Uuid,
    groups: &[ObjectGroup],
) -> Result<(), ObjectError> {
    let region_text = uuid_text(region);
    for group in groups {
        let Some(root) = group.parts.first() else {
            continue;
        };
        let group_id = uuid_text(root.uuid);
        for (index, part) in group.parts.iter().enumerate() {
            let start = if index == 0 {
                group.rez_parameter.as_deref()
            } else {
                None
            };
            insert_prim(tx, part, &group_id, &region_text, start).await?;
            insert_shape(tx, part).await?;
            replace_items(tx, part).await?;
        }
    }
    Ok(())
}

/// [`crate::persist::remove_group`] on a MySQL pool: `RemoveObject`'s three
/// deletes as subqueries, prims last so the shapes and items still find their
/// UUIDs. `MySQLSimulationData.RemoveObject` selects by `SceneGroupID` alone;
/// the region id stays out of the predicates, as it does in the pin's MySQL
/// statement. One transaction makes a failed delete leave the group whole.
pub(crate) async fn remove_group(pool: &Pool, group: Uuid) -> Result<(), ObjectError> {
    let Some(mysql) = pool.mysql() else {
        return Err(ObjectError::Store("connection is not MySQL".to_owned()));
    };
    let mut tx = mysql.begin().await.map_err(store)?;
    remove_group_in(&mut tx, group).await?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// [`remove_group`]'s three deletes over a transaction the caller opens and
/// commits, so [`crate::write_backup_batch`] can run them beside a batch's
/// saves in one.
pub(crate) async fn remove_group_in(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    group: Uuid,
) -> Result<(), ObjectError> {
    let group_text = uuid_text(group);
    sqlx::query(
        "DELETE FROM primitems WHERE primID IN (SELECT UUID FROM prims WHERE SceneGroupID = ?)",
    )
    .bind(&group_text)
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    sqlx::query(
        "DELETE FROM primshapes WHERE UUID IN (SELECT UUID FROM prims WHERE SceneGroupID = ?)",
    )
    .bind(&group_text)
    .execute(&mut **tx)
    .await
    .map_err(store)?;
    sqlx::query("DELETE FROM prims WHERE SceneGroupID = ?")
        .bind(&group_text)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

/// [`crate::persist::store_default_parcel_if_absent`] on a MySQL pool: the
/// pin's `REPLACE INTO land` for the default whole-region parcel, and only
/// when this region has no land row. The `COUNT` reads through the column's
/// case-insensitive collation as the SQLite path's `COLLATE NOCASE` does. No
/// `landaccesslist` row is written.
pub(crate) async fn store_default_parcel_if_absent(
    pool: &Pool,
    region: Uuid,
    parcel: &DefaultParcel,
) -> Result<(), ObjectError> {
    let Some(mysql) = pool.mysql() else {
        return Err(ObjectError::Store("connection is not MySQL".to_owned()));
    };
    let region_text = uuid_text(region);
    let mut tx = mysql.begin().await.map_err(store)?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM land WHERE RegionUUID = ?")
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

/// [`crate::persist::store_land_object`] on a MySQL pool:
/// `MySQLSimulationData.StoreLandObject` (779-837) for one parcel, the default
/// whole-region parcel or any other (Q224). One transaction holding the pin's
/// three statements in its own order — `REPLACE INTO land` of `FillLandCommand`'s
/// 45 named values through the 44-column statement, the `landaccesslist` delete,
/// then one insert per entry of the parcel's access list with **no**
/// deduplication.
///
/// The pin runs the three outside any transaction, each on its own
/// `ExecuteNonQuery` under one opened connection (783-834); Ferroan wraps them
/// as D72's write rule wraps `StoreObject`, so a failure halfway leaves the
/// parcel as it was instead of stored-without-its-access-list. The divergence
/// from the pin and its reason are
/// [D-Q224-the-parcel-write-is-one-transaction](../../../docs/decisions/D-Q224-the-parcel-write-is-one-transaction.md).
///
/// The 44 binds pair with `MYSQL_REPLACE_LAND`'s positional placeholders in the
/// statement's column order, not in `FillLandCommand`'s add order: the two differ
/// at `MediaType`/`MediaDescription` (35/36) and at `MediaSize` (37), which the
/// pin builds with `CONCAT(?MediaWidth, ',', ?MediaHeight)` and this builds as
/// one cell the way the SQLite path does. As Q75 records for the prim statements,
/// a bind reordered or dropped here reddens nothing until a container runs; the
/// guard is `cargo xtask regionstore cross`.
pub(crate) async fn store_land_object(
    pool: &Pool,
    region: Uuid,
    land: &StoredLand,
) -> Result<(), ObjectError> {
    let Some(mysql) = pool.mysql() else {
        return Err(ObjectError::Store("connection is not MySQL".to_owned()));
    };
    let parcel = &land.parcel;
    let region_text = uuid_text(region);
    let bitmap = land
        .bitmap
        .clone()
        .unwrap_or_else(|| vec![0xff_u8; DEFAULT_BITMAP_LEN]);
    let mut tx = mysql.begin().await.map_err(store)?;
    sqlx::query(MYSQL_REPLACE_LAND)
        .bind(uuid_text(parcel.id))
        .bind(&region_text)
        .bind(i64::from(parcel.local_id))
        .bind(&bitmap)
        .bind(&parcel.name)
        .bind(&parcel.description)
        .bind(uuid_text(parcel.owner))
        .bind(bit(parcel.group_owned))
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
        // The pin binds `land.Dwell`, a float, into this backend's `int(11)`
        // column and lets the server round it (measured on mysql:8.4: 6.5 -> 7,
        // -6.5 -> -7, 2.5 -> 3, half away from zero). Binding the float
        // reproduces that; SQLite's `INTEGER` column converts client side in
        // .NET, which rounds half to even, and so does PostgreSQL's server
        // (measured on postgres:16: 6.5 -> 6, 7.5 -> 8, -6.5 -> -6, 2.5 -> 2).
        // A dwell that arrives from the store is integral, so the three agree
        // on every value this path carries today.
        .bind(f64::from(parcel.dwell))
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
    sqlx::query(MYSQL_DELETE_LAND_ACCESS)
        .bind(uuid_text(parcel.id))
        .execute(&mut *tx)
        .await
        .map_err(store)?;
    for entry in &parcel.access {
        sqlx::query(MYSQL_INSERT_LAND_ACCESS)
            .bind(uuid_text(parcel.id))
            .bind(uuid_text(entry.agent))
            .bind(i64::from(entry.flags))
            .bind(i64::from(entry.expires))
            .execute(&mut *tx)
            .await
            .map_err(store)?;
    }
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// [`crate::persist::remove_land_object`] on a MySQL pool:
/// `MySQLSimulationData.RemoveLandObject` (759-777), the one delete and **no
/// access delete** — [`MYSQL_DELETE_LAND`]'s doc records what that leaves
/// behind and why the port keeps it.
pub(crate) async fn remove_land_object(pool: &Pool, parcel: Uuid) -> Result<(), ObjectError> {
    let Some(mysql) = pool.mysql() else {
        return Err(ObjectError::Store("connection is not MySQL".to_owned()));
    };
    sqlx::query(MYSQL_DELETE_LAND)
        .bind(uuid_text(parcel))
        .execute(mysql)
        .await
        .map_err(store)?;
    Ok(())
}

async fn insert_prim(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    part: &ObjectPart,
    group: &str,
    region: &str,
    start: Option<&str>,
) -> Result<(), ObjectError> {
    let (sound, gain) = looped_sound(part);
    // `FillPrimCommand` serializes the live animation list the way the SQLite
    // path does (`SerializeAnimations`), null for the part that never had one
    // (docs/found/Q74.md, Q477's enumeration order).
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
    let keyframe = part.raw.keyframe_motion.clone().unwrap_or_default();
    sqlx::query(MYSQL_REPLACE_PRIMS)
        .bind(uuid_text(part.uuid))
        .bind(i64::from(part.creation_date))
        .bind(&part.name)
        .bind(&part.text)
        .bind(&part.description)
        .bind(&part.sit_name)
        .bind(&part.touch_name)
        .bind(i64::from(part.flags))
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
        .bind(f64::from(part.stand_offset[0]))
        .bind(f64::from(part.stand_offset[1]))
        .bind(f64::from(part.stand_offset[2]))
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
        .bind(region)
        .bind(&part.creator_id)
        .bind(uuid_text(part.owner_id))
        .bind(uuid_text(part.group_id))
        .bind(uuid_text(part.last_owner_id))
        .bind(uuid_text(part.rezzer_id))
        .bind(group)
        .bind(i64::from(part.pay_price[0]))
        .bind(i64::from(part.pay_price[1]))
        .bind(i64::from(part.pay_price[2]))
        .bind(i64::from(part.pay_price[3]))
        .bind(i64::from(part.pay_price[4]))
        // [`crate::persist::looped_sound`] answers the id and the PostgreSQL
        // column is `uuid`, so this formats it for MySQL's `char(36)`.
        .bind(uuid_text(sound))
        .bind(gain)
        // The MySQL store keeps these two raw blobs; the SQLite store's
        // base64 text is `fillPrimRow`'s own spelling, not the column's.
        .bind(&part.texture_animation)
        .bind(f64::from(part.camera_eye[0]))
        .bind(f64::from(part.camera_eye[1]))
        .bind(f64::from(part.camera_eye[2]))
        .bind(f64::from(part.camera_at[0]))
        .bind(f64::from(part.camera_at[1]))
        .bind(f64::from(part.camera_at[2]))
        .bind(bit(part.force_mouselook))
        .bind(i64::from(part.script_access_pin))
        .bind(bit(part.allowed_drop))
        .bind(bit(part.die_at_edge))
        .bind(i64::from(part.sale_price))
        .bind(sbyte(part.sale_type))
        .bind(channel(part.color, 16))
        .bind(channel(part.color, 8))
        .bind(channel(part.color, 0))
        .bind(channel(part.color, 24))
        .bind(&part.particles)
        .bind(sbyte(part.click_action))
        .bind(sbyte(part.material))
        .bind(uuid_text(part.collision_sound))
        .bind(f64::from(part.collision_sound_volume))
        .bind(bit(part.pass_touches))
        .bind(bit(part.pass_collisions))
        .bind(i64::from(part.link_num))
        .bind(&part.media_url)
        .bind(&keyframe)
        .bind(f64::from(part.attached_pos[0]))
        .bind(f64::from(part.attached_pos[1]))
        .bind(f64::from(part.attached_pos[2]))
        .bind(i64::from(part.physics_shape_type))
        .bind(f64::from(part.density))
        .bind(f64::from(part.gravity_modifier))
        .bind(f64::from(part.friction))
        .bind(f64::from(part.restitution))
        .bind(vehicle)
        .bind(inertia)
        .bind(part.raw.dyn_attrs.as_deref())
        .bind(i64::from(part.rotation_axis_locks))
        .bind(animations)
        .bind(f64::from(part.sit_active_range))
        .bind(i64::from(part.pseudo_crc.unwrap_or(0)))
        .bind(part.raw.linkset_data.as_deref())
        .bind(bit(part.allow_unsit))
        .bind(bit(part.scripted_sit_only))
        .bind(start)
        .bind(explicit_sit(part))
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

async fn insert_shape(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    part: &ObjectPart,
) -> Result<(), ObjectError> {
    let shape = &part.shape;
    sqlx::query(MYSQL_REPLACE_PRIMSHAPES)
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
        .bind(&shape.texture)
        .bind(&shape.extra_params)
        .bind(i64::from(shape.state))
        .bind(i64::from(shape.last_attach_point))
        .bind(part.raw.media.as_deref())
        .bind(part.raw.mat_ovrd.as_deref())
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

/// `StorePrimInventory`: the part's item rows are deleted by its UUID and the
/// current set replaces them, in the inventory's stored order. An empty set
/// still deletes, which is the pin's own early return after the delete.
async fn replace_items(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    part: &ObjectPart,
) -> Result<(), ObjectError> {
    sqlx::query("DELETE FROM primitems WHERE primID = ?")
        .bind(uuid_text(part.uuid))
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    for item in &part.items {
        insert_item(tx, item).await?;
    }
    Ok(())
}

async fn insert_item(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    item: &InventoryItem,
) -> Result<(), ObjectError> {
    sqlx::query(MYSQL_INSERT_PRIMITEMS)
        .bind(i64::from(item.inv_type))
        .bind(i64::from(item.asset_type))
        .bind(&item.name)
        .bind(&item.description)
        .bind(i64::from(item.creation_date))
        .bind(i64::from(item.next_permissions))
        .bind(i64::from(item.current_permissions))
        .bind(i64::from(item.base_permissions))
        .bind(i64::from(item.everyone_permissions))
        .bind(i64::from(item.group_permissions))
        .bind(i64::from(item.flags))
        .bind(uuid_text(item.item_id))
        // `FillItemCommand` writes the item's own `ParentPartID`, which for a
        // row in this part's inventory is this part's UUID.
        .bind(uuid_text(item.parent_part_id))
        .bind(uuid_text(item.asset_id))
        .bind(uuid_text(item.parent_id))
        .bind(&item.creator_id)
        .bind(uuid_text(item.owner_id))
        // The pin's statement lists `groupID` before `lastOwnerID`; its
        // `FillItemCommand` adds the two named parameters in the opposite
        // order, and a positional bind copied from that fill order swaps the
        // two cells. The swap fixture's item is the witness: its two ids
        // differ, so the comparison reddens on either pairing.
        .bind(uuid_text(item.group_id))
        .bind(uuid_text(item.last_owner_id))
        .bind(uuid_text(item.experience_id))
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

async fn insert_default_parcel(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    region: &str,
    parcel: &DefaultParcel,
) -> Result<(), ObjectError> {
    let bitmap = vec![0xff_u8; DEFAULT_BITMAP_LEN];
    let zero = uuid_text(Uuid::nil());
    sqlx::query(MYSQL_REPLACE_LAND)
        .bind(uuid_text(parcel.id))
        .bind(region)
        .bind(i64::from(parcel.local_id))
        .bind(&bitmap)
        .bind(DEFAULT_PARCEL_NAME)
        .bind("")
        .bind(uuid_text(parcel.owner))
        .bind(bit(false))
        .bind(DEFAULT_PARCEL_AREA)
        .bind(0_i64)
        .bind(0_i64)
        .bind(i64::from(parcel.claim_date))
        .bind(0_i64)
        .bind(&zero)
        .bind(0_i64)
        .bind(0_i64)
        .bind(i64::from(DEFAULT_PARCEL_FLAGS))
        .bind(DEFAULT_PARCEL_LANDING_TYPE)
        .bind(0_i64)
        .bind(&zero)
        .bind("")
        .bind("")
        .bind(0.0_f64)
        .bind(0_i64)
        .bind(&zero)
        .bind(0.0_f64)
        .bind(0.0_f64)
        .bind(0.0_f64)
        .bind(0.0_f64)
        .bind(0.0_f64)
        .bind(0.0_f64)
        .bind(&zero)
        .bind(0_i64)
        .bind(0.0_f64)
        .bind(DEFAULT_PARCEL_MEDIA_TYPE)
        .bind("")
        .bind(DEFAULT_PARCEL_MEDIA_SIZE)
        .bind(bit(false))
        .bind(bit(false))
        .bind(bit(false))
        .bind(bit(true))
        .bind(bit(true))
        .bind(bit(true))
        .bind("")
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

fn store(error: sqlx::Error) -> ObjectError {
    ObjectError::Store(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::blank_part;

    /// The four statements carry one value expression per column, and the
    /// column counts are the pin's: 103 prims, 30 primshapes, 20 primitems
    /// and 44 land. The primshapes `Shape` slot is the pin's literal `0`, so
    /// that statement carries 29 placeholders for its 30 columns and the
    /// others carry one each. What reddens here is the statement's own
    /// agreement: a placeholder added to or dropped from the column list or
    /// the value list moves one of the three counts. The `.bind()` chains
    /// beside the four statements are not checked by this test; pairing a
    /// bind with its column rests on the swap, `cargo xtask regionstore
    /// cross`, which compares every cell the pin's own store path writes.
    #[test]
    fn every_statement_has_one_value_per_column() {
        for (statement, columns, placeholders) in [
            (MYSQL_REPLACE_PRIMS, 103, 103),
            (MYSQL_REPLACE_PRIMSHAPES, 30, 29),
            (MYSQL_INSERT_PRIMITEMS, 20, 20),
            (MYSQL_REPLACE_LAND, 44, 44),
            (MYSQL_INSERT_LAND_ACCESS, 4, 4),
        ] {
            let (list, values) = statement
                .split_once(") VALUES (")
                .unwrap_or_else(|| panic!("no VALUES clause"));
            let listed = list.split_once('(').expect("no column list").1.trim();
            assert_eq!(listed.split(',').count(), columns, "column count");
            let slots: Vec<&str> = values
                .trim_end_matches(')')
                .split(',')
                .map(str::trim)
                .collect();
            assert_eq!(slots.len(), columns, "value slot count");
            assert_eq!(
                slots.iter().filter(|slot| **slot == "?").count(),
                placeholders,
                "placeholder count"
            );
        }
    }

    /// Q224: the two differences this backend shows against the other two. Its
    /// access insert names the fourth column SQLite's `landaccesslist` does not
    /// have (`RegionStore.migrations` 209-214 carries `Expires int(11) NOT NULL
    /// DEFAULT '0'`; SQLite's 195-198 has three columns), and its removal is one
    /// delete with no access half — `MySQLSimulationData.cs` 759-777 against
    /// SQLite's 1055-1064 and PostgreSQL's 879-886 — so a removed parcel's access
    /// rows stand behind it here and nowhere else.
    #[test]
    fn the_mysql_access_list_pair_is_four_columns_and_the_removal_has_no_second_delete() {
        assert_eq!(
            MYSQL_INSERT_LAND_ACCESS.matches('?').count(),
            4,
            "LandUUID, AccessUUID, Flags, Expires"
        );
        assert!(
            MYSQL_INSERT_LAND_ACCESS.contains("Expires"),
            "the column SQLite's table has no counterpart for"
        );
        assert_eq!(MYSQL_DELETE_LAND.matches('?').count(), 1);
        assert!(
            !MYSQL_DELETE_LAND.contains("landaccesslist"),
            "the pin's MySQL removal has no access delete"
        );
    }

    /// `unchecked((sbyte)(value))` wraps past 127 the way the pin's cast does:
    /// 200 stores as -56 in the `tinyint` column, not 200.
    #[test]
    fn the_pin_sbyte_cast_wraps_past_127() {
        assert_eq!(sbyte(0), 0);
        assert_eq!(sbyte(127), 127);
        assert_eq!(sbyte(128), -128);
        assert_eq!(sbyte(200), -56);
        assert_eq!(sbyte(255), -1);
    }

    /// The MySQL column is `char(36)`, so the shared rule's UUID is formatted
    /// here and the PostgreSQL path binds it unwrapped. The two texts below are
    /// what `insert_prim` binds for a part with the loop flag off and on.
    #[test]
    fn the_looping_sound_is_formatted_for_a_char_column() {
        let mut part = blank_part();
        part.sound = Uuid::from_u128(0x75);
        part.sound_gain = 0.25;

        part.sound_flags = 0;
        let (sound, gain) = looped_sound(&part);
        assert_eq!(
            (uuid_text(sound), gain),
            ("00000000-0000-0000-0000-000000000000".to_owned(), 0.0)
        );

        part.sound_flags = 1;
        let (sound, gain) = looped_sound(&part);
        assert_eq!(
            (uuid_text(sound), gain),
            ("00000000-0000-0000-0000-000000000075".to_owned(), 0.25)
        );
    }
}
