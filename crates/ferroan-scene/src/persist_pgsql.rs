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
//   Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs
//     (StoreObject, StoreSceneObjectPrim, StoreSceneObjectPrimShapes,
//      RemoveObject, StorePrimInventory, StoreLandObject, RemoveLandObject,
//      CreatePrimParameters, CreatePrimShapeParameters,
//      CreatePrimInventoryParameters, CreateLandParameters)
//   Source/OpenSim.Data.PGSQL/PGSQLManager.cs
//     (DbtypeFromType, CreateParameterValue, CreateParameter,
//      CreateParameterNullBytea)
//   Source/OpenSim.Data.PGSQL/Resources/RegionStore.migrations
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The queue row cites 41f18f983bb2bfc82e033fed410d361ba57d5aa4 (Pin9). The two
// pins' store paths differ in one statement: `StorePrimInventory`'s delete
// gained `or "itemID" = any(:itemIDs)` at Pin10 (`PGSQLSimulationData.cs` 551
// against 494). `PGSQLManager.cs` and `RegionStore.migrations` are identical at
// both. docs/found/Q75b.md records the choice and the difference.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! PostgreSQL backup of one region's prims and its default parcel (P2.9b, D38).
//!
//! [`save_groups`] is `StoreObject` plus each part's `StorePrimInventory`
//! replacement, in one transaction: `UPDATE prims` and then
//! `INSERT INTO prims … where not EXISTS` per part, the same pair for
//! `primshapes`, then the part's `primitems` rows deleted and re-inserted. The
//! pin's `StoreObject` writes no item rows and the backup pass reaches them
//! through `SceneObjectPartInventory.ProcessInventoryBackup`, the same batch
//! [`crate::persist_mysql`] documents and docs/found/Q75.md records for that
//! backend. A part that left the group keeps its old rows until
//! [`remove_group`], as on SQLite (docs/found/Q74.md).
//!
//! The pin sends each prim's pair as one command text and Npgsql runs the two
//! statements together. PostgreSQL's extended protocol refuses more than one
//! command in a prepared statement, so each pair is sent as two statements
//! inside the one transaction (D72), which reaches the same rows in the same
//! order.
//!
//! Every `$n` in a statement below is a position in the parameter array its
//! `Create…Parameters` fills, in that function's add order, so a `$n` reads
//! straight across to the `.bind()` chain. `PGSQLManager.CreateParameter` fixes
//! the wire type of each position: a string is `Varchar`, a `double` or `float`
//! is `Double`, an `int`, a `uint` and a `sbyte` are `Integer` (the last two
//! narrowed unchecked), a `bool` is `Boolean`, a `UUID` is `Uuid`, a `byte` is
//! `Smallint`, a `byte[]` is `Bytea`, a `ulong` is `Bigint`, and everything else
//! — every enum, and `long` — is `Varchar`. `CreateParameter` also turns a null
//! argument into `""` (line 269), so no null reaches a column except through
//! `CreateParameterNullBytea`, which is the one genuine NULL bytea in the prim
//! statements: `sopanims`.
//!
//! The columns PostgreSQL writes are not MySQL's, and each divergence is the
//! pin's own:
//!
//! * `UPDATE prims` assigns 90 of the 97 values. `SaleType`, `ColorR`,
//!   `ColorG`, `ColorB`, `ColorA` and `ParticleSystem` are in no assignment, so
//!   a re-store leaves those six cells alone where MySQL's `REPLACE INTO`
//!   rewrites them.
//! * `SaleType`, `ClickAction` and `Material` take no `sbyte` cast: 201 stores
//!   as 201 in a `smallint` column where MySQL's `tinyint` holds -55.
//! * `DynAttrs`, `linksetdata` and `StartStr` are empty text where the part has
//!   none, never NULL, through the `""` rule above. `primitems."creationDate"`
//!   is a `varchar(255)` column the pin fills with the item's narrowed `uint`.
//! * The schema has no `KeyframeMotion`, `AllowUnsit`, `ScriptedSitOnly`,
//!   `AttachedPosX/Y/Z` or `primshapes."LastAttachPoint"` column, so those parts
//!   of [`ObjectPart`] reach no cell here and keep the schema default.
//! * `"CreatorID"` and `primitems."creatorID"` are `varchar(255)` — migrations
//!   30 to 33 converted them for Hypergrid support — while every other id column
//!   is `uuid`. The rename left an orphaned `"CreatorIDOld"` and
//!   `"creatorIDOld"` that no statement writes and that keep the schema default;
//!   both appear in the swap's dump and neither backend touches them.
//! * `StorePrimInventory`'s delete is `where "primID" = $1 or "itemID" = any($2)`
//!   at Pin10. The item-id arm is why a row the load wrote under another prim's
//!   id does not collide on the key when this part writes it again.
//! * `StoreLandObject` deletes and re-inserts — `RemoveLandObject` then
//!   `INSERT INTO land` — there being no `REPLACE INTO`. `MediaSize` is the
//!   pin's `$37::text || ',' || $38::text` of the fixture's two zero widths, and
//!   `SeeAVs`, `AnyAVSounds` and `GroupAVSounds` are the pin's
//!   `::int::smallint` casts of three booleans into `smallint` columns.
//! * The pin's INSERT select list spells `:LinksetData` where the parameter is
//!   `linksetdata`; Npgsql resolves a parameter name case-insensitively, so the
//!   cell holds the linkset bytes. [`PGSQL_INSERT_PRIMS`] spells `$96`, which is
//!   the same value.
//!
//! [`remove_group`] is `RemoveObject`: three deletes selecting the group's prim
//! UUIDs by `SceneGroupID` with no region predicate, as the pin's has none, in
//! the pin's order — shapes, items, prims. The pin runs them on one connection
//! with no transaction; Ferroan runs them in one (D72), so a failed delete
//! leaves the group whole where the pin's three commands can leave it half
//! deleted.
//!
//! [`store_default_parcel_if_absent`] is `StoreLandObject` for the default
//! whole-region parcel only, and only when the region has no land row: the
//! pin's `RemoveLandObject` followed by its `INSERT INTO land` with
//! `CreateLandParameters`'s 45 values for the fixture [`LandData`]. No
//! `landaccesslist` row is written (P2.9a's rule; non-default parcels and their
//! access lists are P2.0e4.w1). Under that guard both of `RemoveLandObject`'s
//! deletes find nothing, and they are ported because they are the pin's first
//! step, not because anything is expected to be there.
//!
//! [`looped_sound`] is shared with the MySQL half and lives in
//! [`crate::persist`].

use ferroan_db::Pool;
use uuid::Uuid;

use crate::error::ObjectError;
use crate::objects::{InventoryItem, ObjectGroup, ObjectPart};
use crate::parcels::Parcel;
use crate::persist::{
    DEFAULT_BITMAP_LEN, DEFAULT_PARCEL_AREA, DEFAULT_PARCEL_FLAGS, DEFAULT_PARCEL_LANDING_TYPE,
    DEFAULT_PARCEL_MEDIA_TYPE, DEFAULT_PARCEL_NAME, DefaultParcel, StoredLand, bit, channel,
    explicit_sit, looped_sound,
};

/// `StoreSceneObjectPrim`'s `UPDATE prims` arm: 90 of `CreatePrimParameters`' 97 values, in the pin's order. `OMITTED_ON_UPDATE` names the six it leaves alone.
const PGSQL_UPDATE_PRIMS: &str = r##"UPDATE prims SET
"CreationDate" = $3, "Name" = $4, "Text" = $6, "Description" = $11, "SitName" = $12,
"TouchName" = $13, "ObjectFlags" = $14, "OwnerMask" = $20, "NextOwnerMask" = $21, "GroupMask" = $22,
"EveryoneMask" = $23, "BaseMask" = $24, "PositionX" = $25, "PositionY" = $26, "PositionZ" = $27,
"GroupPositionX" = $28, "GroupPositionY" = $29, "GroupPositionZ" = $30, "VelocityX" = $31,
"VelocityY" = $32, "VelocityZ" = $33, "AngularVelocityX" = $34, "AngularVelocityY" = $35,
"AngularVelocityZ" = $36, "AccelerationX" = $37, "AccelerationY" = $38,
"AccelerationZ" = $39, "RotationX" = $40, "RotationY" = $41, "RotationZ" = $42, "RotationW" = $43,
"SitTargetOffsetX" = $44, "SitTargetOffsetY" = $45, "SitTargetOffsetZ" = $46,
"SitTargetOrientW" = $47, "SitTargetOrientX" = $48, "SitTargetOrientY" = $49,
"SitTargetOrientZ" = $50, "RegionUUID" = $2, "CreatorID" = $15, "OwnerID" = $16, "GroupID" = $17,
"LastOwnerID" = $18, "SceneGroupID" = $5, "PayPrice" = $56, "PayButton1" = $57, "PayButton2" = $58,
"PayButton3" = $59, "PayButton4" = $60, "LoopedSound" = $61, "LoopedSoundGain" = $62,
"TextureAnimation" = $63, "CameraEyeOffsetX" = $65,
"CameraEyeOffsetY" = $66, "CameraEyeOffsetZ" = $67, "CameraAtOffsetX" = $68,
"CameraAtOffsetY" = $69, "CameraAtOffsetZ" = $70, "ForceMouselook" = $71,
"ScriptAccessPin" = $72, "AllowedDrop" = $73, "DieAtEdge" = $74, "SalePrice" = $75,
"PhysicsShapeType" = $88, "Density" = $89, "GravityModifier" = $90, "Friction" = $91, "Restitution" = $92,
"PassCollisions" = $82, "RotationAxisLocks" = $93, "RezzerID" = $19,
"ClickAction" = $77, "Material" = $78, "CollisionSound" = $79, "CollisionSoundVolume" = $80, "PassTouches" = $81,
"LinkNumber" = $83, "MediaURL" = $84, "DynAttrs" = $87, "Vehicle" = $85,
"PhysInertia" = $86, "standtargetx" =$52, "standtargety" =$53, "standtargetz" =$54,
"sitactrange" =$55, "pseudocrc" = $94, "sopanims" = $95, "linksetdata" =$96, "StartStr" = $97,
"SitTargetActive" = $51
WHERE "UUID" = $1 ;"##;

/// `StoreSceneObjectPrim`'s `INSERT INTO prims … select … where not EXISTS` arm: all 97 values, the pin's column order.
const PGSQL_INSERT_PRIMS: &str = r##"INSERT INTO
prims (
"UUID", "CreationDate", "Name", "Text", "Description", "SitName", "TouchName", "ObjectFlags", "OwnerMask", "NextOwnerMask", "GroupMask",
"EveryoneMask", "BaseMask", "PositionX", "PositionY", "PositionZ", "GroupPositionX", "GroupPositionY", "GroupPositionZ", "VelocityX",
"VelocityY", "VelocityZ", "AngularVelocityX", "AngularVelocityY", "AngularVelocityZ", "AccelerationX", "AccelerationY", "AccelerationZ",
"RotationX", "RotationY", "RotationZ", "RotationW", "SitTargetOffsetX", "SitTargetOffsetY", "SitTargetOffsetZ", "SitTargetOrientW",
"SitTargetOrientX", "SitTargetOrientY", "SitTargetOrientZ", "RegionUUID", "CreatorID", "OwnerID", "GroupID", "LastOwnerID", "SceneGroupID",
"PayPrice", "PayButton1", "PayButton2", "PayButton3", "PayButton4", "LoopedSound", "LoopedSoundGain", "TextureAnimation",
"CameraEyeOffsetX", "CameraEyeOffsetY", "CameraEyeOffsetZ", "CameraAtOffsetX", "CameraAtOffsetY", "CameraAtOffsetZ",
"ForceMouselook", "ScriptAccessPin", "AllowedDrop", "DieAtEdge", "SalePrice", "SaleType", "ColorR", "ColorG", "ColorB", "ColorA",
"ParticleSystem", "ClickAction", "Material", "CollisionSound", "CollisionSoundVolume", "PassTouches", "LinkNumber", "MediaURL", "DynAttrs",
"PhysicsShapeType", "Density", "GravityModifier", "Friction", "Restitution", "PassCollisions", "RotationAxisLocks", "RezzerID" , "Vehicle", "PhysInertia",
"standtargetx", "standtargety", "standtargetz", "sitactrange", "pseudocrc", "sopanims", "linksetdata", "StartStr", "SitTargetActive"
) Select
$1, $3, $4, $6, $11, $12, $13, $14, $20, $21, $22,
$23, $24, $25, $26, $27, $28, $29, $30, $31,
$32, $33, $34, $35, $36, $37, $38, $39,
$40, $41, $42, $43, $44, $45, $46, $47,
$48, $49, $50, $2, $15, $16, $17, $18, $5,
$56, $57, $58, $59, $60, $61, $62, $63,
$65, $66, $67, $68, $69, $70,
$71, $72, $73, $74, $75, $76, $7, $8, $9, $10,
$64, $77, $78, $79, $80, $81, $83, $84, $87,
$88, $89, $90, $91, $92, $82, $93, $19, $85, $86,
$52, $53, $54,$55, $94, $95, $96, $97, $51
where not EXISTS (SELECT "UUID" FROM prims WHERE "UUID" = $1);"##;

/// `StoreSceneObjectPrimShapes`'s `UPDATE primshapes` arm: 28 of the 29 values, `"UUID"` in the predicate.
const PGSQL_UPDATE_PRIMSHAPES: &str = r##"UPDATE primshapes SET
"Shape" = $2, "ScaleX" = $3, "ScaleY" = $4, "ScaleZ" = $5, "PCode" = $6, "PathBegin" = $7,
"PathEnd" = $8, "PathScaleX" = $9, "PathScaleY" = $10, "PathShearX" = $11, "PathShearY" = $12,
"PathSkew" = $13, "PathCurve" = $14, "PathRadiusOffset" = $15, "PathRevolutions" = $16,
"PathTaperX" = $17, "PathTaperY" = $18, "PathTwist" = $19, "PathTwistBegin" = $20,
"ProfileBegin" = $21, "ProfileEnd" = $22, "ProfileCurve" = $23, "ProfileHollow" = $24,
"Texture" = $25, "ExtraParams" = $26, "State" = $27, "Media" = $28, "MatOvrd" = $29
WHERE "UUID" = $1 ;"##;

/// `StoreSceneObjectPrimShapes`'s `INSERT INTO primshapes … select … where not EXISTS` arm: all 29 values.
const PGSQL_INSERT_PRIMSHAPES: &str = r##"INSERT INTO
primshapes (
"UUID", "Shape", "ScaleX", "ScaleY", "ScaleZ", "PCode", "PathBegin", "PathEnd", "PathScaleX", "PathScaleY", "PathShearX", "PathShearY",
"PathSkew", "PathCurve", "PathRadiusOffset", "PathRevolutions", "PathTaperX", "PathTaperY", "PathTwist", "PathTwistBegin", "ProfileBegin",
"ProfileEnd", "ProfileCurve", "ProfileHollow", "Texture", "ExtraParams", "State", "Media", "MatOvrd"
)
Select
$1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
$13, $14, $15, $16, $17, $18, $19, $20, $21,
$22, $23, $24, $25, $26, $27, $28, $29
where not EXISTS (SELECT "UUID" FROM primshapes WHERE "UUID" = $1);"##;

/// `StorePrimInventory`'s insert, one row per item, after its delete. The pin's column order, which is also `CreatePrimInventoryParameters`' add order.
const PGSQL_INSERT_PRIMITEMS: &str = r##"INSERT INTO primitems (
"itemID","primID","assetID","parentFolderID","invType","assetType","name","description","creationDate","creatorID","ownerID","lastOwnerID","groupID",
"nextPermissions","currentPermissions","basePermissions","everyonePermissions","groupPermissions","flags","experienceID")
VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,
$12,$13,$14,$15,$16,$17,$18,$19,$20)"##;

/// `StorePrimInventory`'s delete at Pin10. The item-id arm is why a row the load wrote under another prim's id does not collide on the key when this part writes it again.
const PGSQL_DELETE_PRIMITEMS: &str =
    r##"delete from primitems where "primID" = $1 or "itemID" = any($2)"##;

/// `StoreLandObject`'s insert: 44 columns and `CreateLandParameters`'s 45 values. `MediaSize` is the pin's `::text` concatenation of `MediaWidth` and `MediaHeight`, and the three sound columns are the pin's `::int::smallint` casts of booleans.
const PGSQL_INSERT_LAND: &str = r##"INSERT INTO land
("UUID","RegionUUID","LocalLandID","Bitmap","Name","Description","OwnerUUID","IsGroupOwned","Area","AuctionID","Category","ClaimDate","ClaimPrice",
"GroupUUID","SalePrice","LandStatus","LandFlags","LandingType","MediaAutoScale","MediaTextureUUID","MediaURL","MusicURL","PassHours","PassPrice",
"SnapshotUUID","UserLocationX","UserLocationY","UserLocationZ","UserLookAtX","UserLookAtY","UserLookAtZ","AuthbuyerID","OtherCleanTime","Dwell",
"MediaType","MediaDescription","MediaSize","MediaLoop","ObscureMusic","ObscureMedia","SeeAVs","AnyAVSounds","GroupAVSounds",
"environment")
VALUES
($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,
$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,
$25,$26,$27,$28,$29,$30,$31,$32,$33,$34,
$36,$35,$37::text || ',' || $38::text,$39,$40,$41,$42::int::smallint,
$43::int::smallint,$44::int::smallint,$45)"##;

/// `RemoveLandObject`'s first delete.
const PGSQL_DELETE_LAND: &str = r##"delete from land where "UUID"=$1"##;

/// `RemoveLandObject`'s second delete. The pin's `StoreLandObject` (819-863)
/// calls `RemoveLandObject` first, so this is how a stored parcel's old access
/// rows are cleared before the new ones go in, through the two deletes at
/// 879-886. Q648's gate on the default-parcel store write made this look dead —
/// the sentence that stood here said the delete "finds nothing" under that
/// guard — and Q224 opened the gate, so it is live for every parcel this backend
/// stores, and [`crate::persist::remove_land_object`] runs it on the way out.
const PGSQL_DELETE_LAND_ACCESS: &str = r##"delete from landaccesslist where "LandUUID"=$1"##;

/// `StoreLandObject`'s access insert (849), one execution per entry of the
/// parcel's list and no deduplication — SQLite's `HashSet` at 1114-1118 has no
/// counterpart here. Four columns: this backend's `landaccesslist` gained
/// `"Expires" integer NOT NULL DEFAULT 0` at `RegionStore.migrations` 1103, and
/// `CreateLandAccessParameters` (1778-1790) writes it, so the load reads it back
/// (`BuildLandAccessData` 1266-1273). SQLite's table has no such column at
/// all (`RegionStore.migrations` 195-198), which is the one place the three
/// schemas differ on the access list.
const PGSQL_INSERT_LAND_ACCESS: &str = r##"INSERT INTO landaccesslist ("LandUUID","AccessUUID","Flags","Expires") VALUES ($1,$2,$3,$4)"##;

/// `RemoveObject`'s first delete.
const PGSQL_DELETE_PRIMSHAPES: &str = r##"DELETE FROM PRIMSHAPES WHERE "UUID" in (SELECT "UUID" FROM PRIMS WHERE "SceneGroupID" = $1)"##;

/// `RemoveObject`'s second delete.
const PGSQL_DELETE_PRIMITEMS_BY_GROUP: &str = r##"DELETE FROM PRIMITEMS WHERE "primID" in (SELECT "UUID" FROM PRIMS WHERE "SceneGroupID" = $1)"##;

/// `RemoveObject`'s third delete.
const PGSQL_DELETE_PRIMS: &str = r##"DELETE FROM PRIMS WHERE "SceneGroupID" = $1"##;

/// The six values `CreatePrimParameters` adds that `StoreSceneObjectPrim`'s
/// `UPDATE` arm assigns to no column: `SaleType` (76), `ColorR` (7), `ColorG`
/// (8), `ColorB` (9), `ColorA` (10) and `ParticleSystem` (64). Only the test
/// below reads it, so it is gated rather than left dead in a library build.
#[cfg(test)]
const OMITTED_ON_UPDATE: &[u32] = &[7, 8, 9, 10, 64, 76];

/// `CreatePrimShapeParameters`' `CreateParameter("Shape", 0)`, the pin's
/// literal for the box shape enum, bound like every other value.
const PIN_SHAPE_PARAMETER: i32 = 0;

/// `(int)value`, the pin's unchecked narrowing of a `uint` into an `Integer`
/// parameter (`PGSQLManager.cs` 185). It wraps past `i32::MAX` the way the cast
/// does, and `primitems."creationDate"` is a `varchar(255)` column the pin fills
/// with the narrowed value's text.
fn narrowed(value: u32) -> i32 {
    value as i32
}

/// `CreatePrimParameters`' 97 values gathered once per part. The pin's `UPDATE`
/// and its `INSERT … select` read one parameter array, and sqlx's fluent bind
/// changes the query's type at every call, so the two chains cannot share a
/// value; [`bind_prim_values`] is what keeps them one chain.
struct PrimValues<'a> {
    part: &'a ObjectPart,
    group: Uuid,
    region: Uuid,
    start: Option<&'a str>,
    sound: Uuid,
    gain: f64,
    animations: Option<Vec<u8>>,
    vehicle: String,
    inertia: String,
}

/// The default parcel's 45 values. `Bitmap` is the 512-byte square the two
/// other backends write, built once by the caller.
struct ParcelValues<'a> {
    parcel: &'a DefaultParcel,
    region: Uuid,
    bitmap: &'a [u8],
}

/// `CreatePrimParameters`' 97 binds, in its add order. Both prim statements invoke it, so the two chains cannot diverge.
macro_rules! bind_prim_values {
    ($query:expr, $v:expr) => {
        $query
            .bind($v.part.uuid)
            .bind($v.region)
            .bind($v.part.creation_date)
            .bind(&$v.part.name)
            .bind($v.group)
            .bind(&$v.part.text)
            .bind(channel($v.part.color, 16))
            .bind(channel($v.part.color, 8))
            .bind(channel($v.part.color, 0))
            .bind(channel($v.part.color, 24))
            .bind(&$v.part.description)
            .bind(&$v.part.sit_name)
            .bind(&$v.part.touch_name)
            .bind(narrowed($v.part.flags))
            .bind(&$v.part.creator_id)
            .bind($v.part.owner_id)
            .bind($v.part.group_id)
            .bind($v.part.last_owner_id)
            .bind($v.part.rezzer_id)
            .bind(narrowed($v.part.owner_mask))
            .bind(narrowed($v.part.next_owner_mask))
            .bind(narrowed($v.part.group_mask))
            .bind(narrowed($v.part.everyone_mask))
            .bind(narrowed($v.part.base_mask))
            .bind(f64::from($v.part.offset[0]))
            .bind(f64::from($v.part.offset[1]))
            .bind(f64::from($v.part.offset[2]))
            .bind(f64::from($v.part.group_position[0]))
            .bind(f64::from($v.part.group_position[1]))
            .bind(f64::from($v.part.group_position[2]))
            .bind(f64::from($v.part.velocity[0]))
            .bind(f64::from($v.part.velocity[1]))
            .bind(f64::from($v.part.velocity[2]))
            .bind(f64::from($v.part.angular_velocity[0]))
            .bind(f64::from($v.part.angular_velocity[1]))
            .bind(f64::from($v.part.angular_velocity[2]))
            .bind(f64::from($v.part.acceleration[0]))
            .bind(f64::from($v.part.acceleration[1]))
            .bind(f64::from($v.part.acceleration[2]))
            .bind(f64::from($v.part.rotation[0]))
            .bind(f64::from($v.part.rotation[1]))
            .bind(f64::from($v.part.rotation[2]))
            .bind(f64::from($v.part.rotation[3]))
            .bind(f64::from($v.part.sit_target_position[0]))
            .bind(f64::from($v.part.sit_target_position[1]))
            .bind(f64::from($v.part.sit_target_position[2]))
            .bind(f64::from($v.part.sit_target_rotation[3]))
            .bind(f64::from($v.part.sit_target_rotation[0]))
            .bind(f64::from($v.part.sit_target_rotation[1]))
            .bind(f64::from($v.part.sit_target_rotation[2]))
            .bind(explicit_sit($v.part))
            .bind(f64::from($v.part.stand_offset[0]))
            .bind(f64::from($v.part.stand_offset[1]))
            .bind(f64::from($v.part.stand_offset[2]))
            .bind(f64::from($v.part.sit_active_range))
            .bind($v.part.pay_price[0])
            .bind($v.part.pay_price[1])
            .bind($v.part.pay_price[2])
            .bind($v.part.pay_price[3])
            .bind($v.part.pay_price[4])
            .bind($v.sound)
            .bind($v.gain)
            .bind(&$v.part.texture_animation)
            .bind(&$v.part.particles)
            .bind(f64::from($v.part.camera_eye[0]))
            .bind(f64::from($v.part.camera_eye[1]))
            .bind(f64::from($v.part.camera_eye[2]))
            .bind(f64::from($v.part.camera_at[0]))
            .bind(f64::from($v.part.camera_at[1]))
            .bind(f64::from($v.part.camera_at[2]))
            .bind(bit($v.part.force_mouselook))
            .bind($v.part.script_access_pin)
            .bind(bit($v.part.allowed_drop))
            .bind(bit($v.part.die_at_edge))
            .bind($v.part.sale_price)
            .bind(i64::from($v.part.sale_type))
            .bind(i64::from($v.part.click_action))
            .bind(i64::from($v.part.material))
            .bind($v.part.collision_sound)
            .bind(f64::from($v.part.collision_sound_volume))
            .bind($v.part.pass_touches)
            .bind($v.part.pass_collisions)
            .bind($v.part.link_num)
            .bind(&$v.part.media_url)
            .bind(&$v.vehicle)
            .bind(&$v.inertia)
            .bind($v.part.raw.dyn_attrs.as_deref().unwrap_or(""))
            .bind(i64::from($v.part.physics_shape_type))
            .bind(f64::from($v.part.density))
            .bind(f64::from($v.part.gravity_modifier))
            .bind(f64::from($v.part.friction))
            .bind(f64::from($v.part.restitution))
            .bind(i64::from($v.part.rotation_axis_locks))
            .bind(i64::from($v.part.pseudo_crc.unwrap_or(0)))
            .bind($v.animations.as_deref())
            .bind($v.part.raw.linkset_data.as_deref().unwrap_or(""))
            .bind($v.start.unwrap_or(""))
    };
}

/// `CreatePrimShapeParameters`' 29 binds, in its add order. Both shape statements invoke it.
macro_rules! bind_shape_values {
    ($query:expr, $v:expr) => {
        $query
            .bind($v.uuid)
            .bind(PIN_SHAPE_PARAMETER)
            .bind(f64::from($v.shape.scale[0]))
            .bind(f64::from($v.shape.scale[1]))
            .bind(f64::from($v.shape.scale[2]))
            .bind(i64::from($v.shape.pcode))
            .bind(i64::from($v.shape.path_begin))
            .bind(i64::from($v.shape.path_end))
            .bind(i64::from($v.shape.path_scale_x))
            .bind(i64::from($v.shape.path_scale_y))
            .bind(i64::from($v.shape.path_shear_x))
            .bind(i64::from($v.shape.path_shear_y))
            .bind(i64::from($v.shape.path_skew))
            .bind(i64::from($v.shape.path_curve))
            .bind(i64::from($v.shape.path_radius_offset))
            .bind(i64::from($v.shape.path_revolutions))
            .bind(i64::from($v.shape.path_taper_x))
            .bind(i64::from($v.shape.path_taper_y))
            .bind(i64::from($v.shape.path_twist))
            .bind(i64::from($v.shape.path_twist_begin))
            .bind(i64::from($v.shape.profile_begin))
            .bind(i64::from($v.shape.profile_end))
            .bind(i64::from($v.shape.profile_curve))
            .bind(i64::from($v.shape.profile_hollow))
            .bind(&$v.shape.texture)
            .bind(&$v.shape.extra_params)
            .bind(i64::from($v.shape.state))
            .bind($v.raw.media.as_deref())
            .bind($v.raw.mat_ovrd.as_deref())
    };
}

/// `CreatePrimInventoryParameters`' 20 binds, in its add order.
macro_rules! bind_item_values {
    ($query:expr, $v:expr) => {
        $query
            .bind($v.item_id)
            .bind($v.parent_part_id)
            .bind($v.asset_id)
            .bind($v.parent_id)
            .bind($v.inv_type)
            .bind($v.asset_type)
            .bind(&$v.name)
            .bind(&$v.description)
            .bind(narrowed($v.creation_date))
            .bind(&$v.creator_id)
            .bind($v.owner_id)
            .bind($v.last_owner_id)
            .bind($v.group_id)
            .bind(narrowed($v.next_permissions))
            .bind(narrowed($v.current_permissions))
            .bind(narrowed($v.base_permissions))
            .bind(narrowed($v.everyone_permissions))
            .bind(narrowed($v.group_permissions))
            .bind(narrowed($v.flags))
            .bind($v.experience_id)
    };
}

/// `CreateLandParameters`'s 45 binds, in its add order.
macro_rules! bind_land_values {
    ($query:expr, $v:expr) => {
        $query
            .bind($v.parcel.id)
            .bind($v.region)
            .bind($v.parcel.local_id)
            .bind($v.bitmap)
            .bind(DEFAULT_PARCEL_NAME)
            .bind("")
            .bind($v.parcel.owner)
            .bind(false)
            .bind(DEFAULT_PARCEL_AREA)
            .bind(0_i32)
            .bind(0_i32)
            .bind($v.parcel.claim_date)
            .bind(0_i32)
            .bind(Uuid::nil())
            .bind(0_i32)
            .bind(0_i32)
            .bind(i64::from(DEFAULT_PARCEL_FLAGS))
            .bind(DEFAULT_PARCEL_LANDING_TYPE)
            .bind(0_i32)
            .bind(Uuid::nil())
            .bind("")
            .bind("")
            .bind(0.0_f64)
            .bind(0_i32)
            .bind(Uuid::nil())
            .bind(0.0_f64)
            .bind(0.0_f64)
            .bind(0.0_f64)
            .bind(0.0_f64)
            .bind(0.0_f64)
            .bind(0.0_f64)
            .bind(Uuid::nil())
            .bind(0_i32)
            .bind(0_i32)
            .bind("")
            .bind(DEFAULT_PARCEL_MEDIA_TYPE)
            .bind(0_i32)
            .bind(0_i32)
            .bind(false)
            .bind(false)
            .bind(false)
            .bind(true)
            .bind(true)
            .bind(true)
            .bind("")
    };
}

/// One stored parcel's 45 values (Q224): [`bind_land_values!`]'s list over a
/// [`Parcel`] instead of the fixture's [`DefaultParcel`], in the same
/// `CreateLandParameters` add order, so `PGSQL_INSERT_LAND`'s `$35`/`$36` swap
/// reads the same two columns from either.
struct StoredParcelValues<'a> {
    parcel: &'a Parcel,
    region: Uuid,
    bitmap: &'a [u8],
}

/// `CreateLandParameters`' 45 binds for a stored parcel. The three sound columns
/// bind `bool` and the statement casts them `::int::smallint`, as
/// [`bind_land_values!`] does: the columns are `smallint`
/// (`RegionStore.migrations` 1172-1174) and the pin sends C# `bool`s, which
/// `DbtypeFromType` answers as `NpgsqlDbType.Boolean` (`PGSQLManager.cs` 82-85).
/// `Dwell` binds the float and lets the server round it into the `integer`
/// column, which Q224 measured on postgres:16 as half to even (6.5 -> 6, 7.5 ->
/// 8, -6.5 -> -6, 2.5 -> 2) — the same rule .NET applies on the SQLite path and
/// the rule MySQL does not apply, whose server rounds half away from zero.
macro_rules! bind_stored_land_values {
    ($query:expr, $v:expr) => {
        $query
            .bind($v.parcel.id)
            .bind($v.region)
            .bind($v.parcel.local_id)
            .bind($v.bitmap)
            .bind(&$v.parcel.name)
            .bind(&$v.parcel.description)
            .bind($v.parcel.owner)
            .bind($v.parcel.group_owned)
            .bind(i64::from($v.parcel.area))
            .bind(i64::from($v.parcel.auction))
            .bind($v.parcel.category)
            .bind($v.parcel.claim_date)
            .bind($v.parcel.claim_price)
            .bind($v.parcel.group)
            .bind($v.parcel.sale_price)
            .bind($v.parcel.status)
            .bind(i64::from($v.parcel.flags))
            .bind(i64::from($v.parcel.landing_type))
            .bind(i32::from($v.parcel.media_auto_scale))
            .bind($v.parcel.media_id)
            .bind(&$v.parcel.media_url)
            .bind(&*$v.parcel.music_url)
            .bind(f64::from($v.parcel.pass_hours))
            .bind($v.parcel.pass_price)
            .bind($v.parcel.snapshot)
            .bind(f64::from($v.parcel.location[0]))
            .bind(f64::from($v.parcel.location[1]))
            .bind(f64::from($v.parcel.location[2]))
            .bind(f64::from($v.parcel.look_at[0]))
            .bind(f64::from($v.parcel.look_at[1]))
            .bind(f64::from($v.parcel.look_at[2]))
            .bind($v.parcel.auth_buyer)
            .bind($v.parcel.other_clean_time)
            .bind(f64::from($v.parcel.dwell))
            .bind(&$v.parcel.media_description)
            .bind(&$v.parcel.media_type)
            .bind($v.parcel.media_size[0])
            .bind($v.parcel.media_size[1])
            .bind($v.parcel.media_loop)
            .bind($v.parcel.obscure_music)
            .bind($v.parcel.obscure_media)
            .bind($v.parcel.see_avs)
            .bind($v.parcel.any_av_sounds)
            .bind($v.parcel.group_av_sounds)
            .bind($v.parcel.environment.as_deref().unwrap_or(""))
    };
}

/// [`crate::persist::save_groups`] on a PostgreSQL pool: one transaction
/// holding every group's prim and shape pair and each part's item replacement,
/// in the batch's order. The batch counts are checked before the dispatcher
/// calls this, as on the other two backends.
pub(crate) async fn save_groups(
    pool: &Pool,
    region: Uuid,
    groups: &[ObjectGroup],
) -> Result<(), ObjectError> {
    let Some(postgres) = pool.postgres() else {
        return Err(ObjectError::Store(
            "connection is not PostgreSQL".to_owned(),
        ));
    };
    let mut tx = postgres.begin().await.map_err(store)?;
    save_groups_in(&mut tx, region, groups).await?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// [`save_groups`]'s writes over a transaction the caller opens and commits, so
/// [`crate::write_backup_batch`] can run a batch's saves and removes in one.
pub(crate) async fn save_groups_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    region: Uuid,
    groups: &[ObjectGroup],
) -> Result<(), ObjectError> {
    for group in groups {
        let Some(root) = group.parts.first() else {
            continue;
        };
        for (index, part) in group.parts.iter().enumerate() {
            let start = if index == 0 {
                group.rez_parameter.as_deref()
            } else {
                None
            };
            upsert_prim(tx, part, root.uuid, region, start).await?;
            upsert_shape(tx, part).await?;
            replace_items(tx, part).await?;
        }
    }
    Ok(())
}

/// [`crate::persist::remove_group`] on a PostgreSQL pool: `RemoveObject`'s
/// three deletes as subqueries, prims last so the shapes and items still find
/// their UUIDs, in the pin's own order (`PGSQLSimulationData.cs` 519–528). The
/// pin selects by `SceneGroupID` alone and never reads its `regionUUID`
/// argument, so the region id stays out of the predicates here too. The pin runs
/// the three on one connection with no transaction (line 514's "Using the non
/// transaction mode"); Ferroan wraps them, so a mid-way failure leaves the group
/// whole instead of half deleted.
pub(crate) async fn remove_group(pool: &Pool, group: Uuid) -> Result<(), ObjectError> {
    let Some(postgres) = pool.postgres() else {
        return Err(ObjectError::Store(
            "connection is not PostgreSQL".to_owned(),
        ));
    };
    let mut tx = postgres.begin().await.map_err(store)?;
    remove_group_in(&mut tx, group).await?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// [`remove_group`]'s three deletes over a transaction the caller opens and
/// commits, so [`crate::write_backup_batch`] can run them beside a batch's
/// saves in one.
pub(crate) async fn remove_group_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group: Uuid,
) -> Result<(), ObjectError> {
    for statement in [
        PGSQL_DELETE_PRIMSHAPES,
        PGSQL_DELETE_PRIMITEMS_BY_GROUP,
        PGSQL_DELETE_PRIMS,
    ] {
        sqlx::query(statement)
            .bind(group)
            .execute(&mut **tx)
            .await
            .map_err(store)?;
    }
    Ok(())
}

/// [`crate::persist::store_default_parcel_if_absent`] on a PostgreSQL pool:
/// `StoreLandObject`'s `RemoveLandObject` pair and then its `INSERT INTO land`,
/// bound with `CreateLandParameters`' 45 values, and only when this region has
/// no land row. The `COUNT` is Ferroan's own guard, as it is on the other two
/// backends: the pin's `StoreLandObject` deletes and inserts unconditionally,
/// on the strength of its comment that a region holds one `land` row (line 821).
/// `RemoveLandObject`'s access delete finds nothing here, because this function
/// writes no `landaccesslist` row for the default parcel. That is a property of
/// the parcel it stores and not of the delete: Q224 leaves the delete live for
/// every stored parcel, under [`PGSQL_DELETE_LAND_ACCESS`].
pub(crate) async fn store_default_parcel_if_absent(
    pool: &Pool,
    region: Uuid,
    parcel: &DefaultParcel,
) -> Result<(), ObjectError> {
    let Some(postgres) = pool.postgres() else {
        return Err(ObjectError::Store(
            "connection is not PostgreSQL".to_owned(),
        ));
    };
    let mut tx = postgres.begin().await.map_err(store)?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM land WHERE \"RegionUUID\" = $1")
        .bind(region)
        .fetch_one(&mut *tx)
        .await
        .map_err(store)?;
    if count == 0 {
        remove_land(&mut tx, parcel.id).await?;
        insert_default_parcel(&mut tx, region, parcel).await?;
    }
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// `StoreSceneObjectPrim`: the `UPDATE` arm and then the `INSERT … where not
/// EXISTS` arm, one bound value list each. A row that exists takes the first
/// statement and no-ops the second; a row that does not takes the second and
/// no-ops the first.
async fn upsert_prim(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    part: &ObjectPart,
    group: Uuid,
    region: Uuid,
    start: Option<&str>,
) -> Result<(), ObjectError> {
    let (sound, gain) = looped_sound(part);
    // `CreatePrimParameters` serializes the live animation list the way the
    // other two backends do (`SerializeAnimations`), and answers a null with
    // `CreateParameterNullBytea`: the one genuine NULL bytea here (Q477's
    // enumeration order, docs/found/Q74.md).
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
    let values = PrimValues {
        part,
        group,
        region,
        start,
        sound,
        gain,
        animations,
        vehicle,
        inertia,
    };
    bind_prim_values!(sqlx::query(PGSQL_UPDATE_PRIMS), values)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    bind_prim_values!(sqlx::query(PGSQL_INSERT_PRIMS), values)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

/// `StoreSceneObjectPrimShapes`: the same pair for one part's shape.
async fn upsert_shape(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    part: &ObjectPart,
) -> Result<(), ObjectError> {
    bind_shape_values!(sqlx::query(PGSQL_UPDATE_PRIMSHAPES), part)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    bind_shape_values!(sqlx::query(PGSQL_INSERT_PRIMSHAPES), part)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

/// `StorePrimInventory`: the part's item rows deleted by its UUID and by the
/// whole current item-id set, then the current set inserted in stored order. An
/// empty set still deletes, and its empty `uuid[]` parameter matches nothing,
/// which is the pin's own behaviour.
async fn replace_items(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    part: &ObjectPart,
) -> Result<(), ObjectError> {
    let item_ids: Vec<Uuid> = part.items.iter().map(|item| item.item_id).collect();
    sqlx::query(PGSQL_DELETE_PRIMITEMS)
        .bind(part.uuid)
        .bind(&item_ids)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    for item in &part.items {
        insert_item(tx, item).await?;
    }
    Ok(())
}

/// `StorePrimInventory`'s insert for one item. `CreatePrimInventoryParameters`'
/// add order is also the statement's column order, so no cell is transposed
/// here — unlike the MySQL fill order, which is not (docs/found/Q75.md).
async fn insert_item(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item: &InventoryItem,
) -> Result<(), ObjectError> {
    bind_item_values!(sqlx::query(PGSQL_INSERT_PRIMITEMS), item)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

/// `RemoveLandObject`, the first step of `StoreLandObject`.
async fn remove_land(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    parcel: Uuid,
) -> Result<(), ObjectError> {
    for statement in [PGSQL_DELETE_LAND, PGSQL_DELETE_LAND_ACCESS] {
        sqlx::query(statement)
            .bind(parcel)
            .execute(&mut **tx)
            .await
            .map_err(store)?;
    }
    Ok(())
}

/// `StoreLandObject`'s insert for the default parcel.
async fn insert_default_parcel(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    region: Uuid,
    parcel: &DefaultParcel,
) -> Result<(), ObjectError> {
    let bitmap = vec![0xff_u8; DEFAULT_BITMAP_LEN];
    let values = ParcelValues {
        parcel,
        region,
        bitmap: &bitmap,
    };
    bind_land_values!(sqlx::query(PGSQL_INSERT_LAND), values)
        .execute(&mut **tx)
        .await
        .map_err(store)?;
    Ok(())
}

/// [`crate::persist::store_land_object`] on a PostgreSQL pool:
/// `PGSQLSimulationData.StoreLandObject` (819-863) for one parcel, the default
/// whole-region parcel or any other (Q224). The pin's three steps in its own
/// order — `RemoveLandObject` (825), then its `INSERT INTO land` with
/// `CreateLandParameters`' 45 values (828-847), then one
/// `INSERT INTO landaccesslist` per entry (849-862) with no deduplication.
///
/// The pin runs those on **three separate connections**, opening and closing one
/// per statement (841-847, 851-862) and `RemoveLandObject`'s two deletes on two
/// more (872-886), with no transaction anywhere. Ferroan wraps the whole store in
/// one, as [`store_default_parcel_if_absent`] below wraps this same pair; the
/// divergence from the pin and its reason are
/// [D-Q224-the-parcel-write-is-one-transaction](../../../docs/decisions/D-Q224-the-parcel-write-is-one-transaction.md).
pub(crate) async fn store_land_object(
    pool: &Pool,
    region: Uuid,
    land: &StoredLand,
) -> Result<(), ObjectError> {
    let Some(postgres) = pool.postgres() else {
        return Err(ObjectError::Store(
            "connection is not PostgreSQL".to_owned(),
        ));
    };
    let parcel = &land.parcel;
    let bitmap = land
        .bitmap
        .clone()
        .unwrap_or_else(|| vec![0xff_u8; DEFAULT_BITMAP_LEN]);
    let mut tx = postgres.begin().await.map_err(store)?;
    remove_land(&mut tx, parcel.id).await?;
    let values = StoredParcelValues {
        parcel,
        region,
        bitmap: &bitmap,
    };
    bind_stored_land_values!(sqlx::query(PGSQL_INSERT_LAND), values)
        .execute(&mut *tx)
        .await
        .map_err(store)?;
    for entry in &parcel.access {
        sqlx::query(PGSQL_INSERT_LAND_ACCESS)
            .bind(parcel.id)
            .bind(entry.agent)
            .bind(i64::from(entry.flags))
            .bind(entry.expires)
            .execute(&mut *tx)
            .await
            .map_err(store)?;
    }
    tx.commit().await.map_err(store)?;
    Ok(())
}

/// [`crate::persist::remove_land_object`] on a PostgreSQL pool:
/// `PGSQLSimulationData.RemoveLandObject` (869-887), the two deletes in the
/// pin's order. Unlike MySQL's, this backend's removal takes the parcel's access
/// list with it.
pub(crate) async fn remove_land_object(pool: &Pool, parcel: Uuid) -> Result<(), ObjectError> {
    let Some(postgres) = pool.postgres() else {
        return Err(ObjectError::Store(
            "connection is not PostgreSQL".to_owned(),
        ));
    };
    let mut tx = postgres.begin().await.map_err(store)?;
    remove_land(&mut tx, parcel).await?;
    tx.commit().await.map_err(store)?;
    Ok(())
}

fn store(error: sqlx::Error) -> ObjectError {
    ObjectError::Store(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `$n` a statement references, parsed. A bare `$` or a number too
    /// large for `u32` answers `u32::MAX`, which no expected list contains, so
    /// the assertion below reddens rather than the test panicking.
    fn numbers(statement: &str) -> Vec<u32> {
        let mut out = Vec::new();
        let mut rest = statement;
        while let Some(index) = rest.find('$') {
            rest = &rest[index + 1..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            let value: u32 = if digits.is_empty() {
                u32::MAX
            } else {
                digits.parse().unwrap_or(u32::MAX)
            };
            out.push(value);
        }
        out
    }

    /// Every statement references exactly the values the `Create…Parameters`
    /// it belongs to adds, and nothing else. The prim `UPDATE` arm is the pin's
    /// own shorter list: it references 91 of the 97. The two prim and shape
    /// INSERTs reference `$1` twice, once as the row's key and once in the
    /// `where not EXISTS` guard, so each carries one more token than it has
    /// values — the guard tests the key it would insert. What reddens here is a
    /// placeholder renumbered, dropped or added in either direction. The
    /// `.bind()` chains are not checked by this test; pairing a bind with its
    /// column rests on the swap, `cargo xtask regionstore cross`, which compares
    /// every cell the pin's own store path writes.
    #[test]
    fn every_statement_references_the_values_its_fill_command_adds() {
        for (statement, count, omit, repeats) in [
            (PGSQL_UPDATE_PRIMS, 97u32, OMITTED_ON_UPDATE, 0usize),
            (PGSQL_INSERT_PRIMS, 97, &[] as &[u32], 1),
            (PGSQL_UPDATE_PRIMSHAPES, 29, &[], 0),
            (PGSQL_INSERT_PRIMSHAPES, 29, &[], 1),
            (PGSQL_INSERT_PRIMITEMS, 20, &[], 0),
            (PGSQL_DELETE_PRIMITEMS, 2, &[], 0),
            (PGSQL_INSERT_LAND, 45, &[], 0),
            (PGSQL_DELETE_LAND, 1, &[], 0),
            (PGSQL_DELETE_LAND_ACCESS, 1, &[], 0),
            (PGSQL_INSERT_LAND_ACCESS, 4, &[], 0),
            (PGSQL_DELETE_PRIMSHAPES, 1, &[], 0),
            (PGSQL_DELETE_PRIMITEMS_BY_GROUP, 1, &[], 0),
            (PGSQL_DELETE_PRIMS, 1, &[], 0),
        ] {
            let want: Vec<u32> = (1..=count).filter(|n| !omit.contains(n)).collect();
            let mut found = numbers(statement);
            let total = found.len();
            found.sort_unstable();
            found.dedup();
            assert_eq!(found, want, "{statement}");
            assert_eq!(total, want.len() + repeats, "{statement}");
        }
    }

    /// Each INSERT lists one column per value slot, and the counts are the
    /// pin's: 97 prims, 29 primshapes, 20 primitems and 44 land. The column
    /// count is read from the quoted identifiers before the first `$`, which is
    /// the column list in all four. Two statements carry one more parameter
    /// token than they have columns: the prim and shape inserts repeat their key
    /// in the `where not EXISTS` guard, and `land`'s `MediaSize` slot is the
    /// pin's two-value expression. What reddens here is a column added to or
    /// dropped from a list without its value, in either list.
    #[test]
    fn every_insert_lists_one_column_per_value() {
        for (statement, columns, parameters) in [
            (PGSQL_INSERT_PRIMS, 97usize, 98usize),
            (PGSQL_INSERT_PRIMSHAPES, 29, 30),
            (PGSQL_INSERT_PRIMITEMS, 20, 20),
            (PGSQL_INSERT_LAND, 44, 45),
            (PGSQL_INSERT_LAND_ACCESS, 4, 4),
        ] {
            let head = match statement.split_once('$') {
                Some((head, _)) => head,
                None => statement,
            };
            assert_eq!(
                head.matches('"').count(),
                columns * 2,
                "{statement}: column count"
            );
            assert_eq!(
                numbers(statement).len(),
                parameters,
                "{statement}: value count"
            );
        }
    }

    /// The pin's `UPDATE prims` assigns 90 of the 97 values and leaves
    /// `SaleType`, `ColorR`, `ColorG`, `ColorB`, `ColorA` and `ParticleSystem`
    /// alone on a re-store, where MySQL's `REPLACE INTO` rewrites all six. The
    /// last loop is the positive control: four columns the arm does assign, so
    /// the first loop cannot pass by matching nothing.
    #[test]
    fn the_update_arm_leaves_the_insert_only_columns_alone() {
        for column in [
            "SaleType",
            "ColorR",
            "ColorG",
            "ColorB",
            "ColorA",
            "ParticleSystem",
        ] {
            let needle = format!("\"{column}\"");
            assert!(
                PGSQL_INSERT_PRIMS.contains(&needle),
                "{column} is in no insert column list"
            );
            assert!(
                !PGSQL_UPDATE_PRIMS.contains(&needle),
                "{column} is assigned by the update arm"
            );
        }
        for column in ["ClickAction", "Material", "PassTouches", "PassCollisions"] {
            assert!(
                PGSQL_UPDATE_PRIMS.contains(&format!("\"{column}\" =")),
                "{column} is in no update assignment"
            );
        }
    }

    /// [`PGSQL_INSERT_LAND_ACCESS`] is the one statement in this file no leg
    /// executes. On PostgreSQL the pin's own `StoreLandObject` throws before it
    /// writes an access row (TB98), so the swap's source holds none, Ferroan's
    /// reader loads an empty list, and the loop over `parcel.access` runs zero
    /// times on every leg. The two tests above check its placeholder count and
    /// its column count; neither reads a name. This one does, against the column
    /// list the oracle captured from the pin's own PostgreSQL schema: the
    /// `# landaccesslist columns:` line of the committed dump, which
    /// `ParcelLegs.cs`'s `Dump` writes off the live reader at the table's
    /// `SELECT *`. A column renamed, reordered or dropped reddens here, and that
    /// is the whole of this statement's coverage until a leg can seed an access
    /// list the pin itself cannot write.
    #[test]
    fn the_access_insert_lists_the_columns_the_pin_schema_records() {
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/regionstore/parcels-postgres.txt"
        );
        let dump = std::fs::read_to_string(fixture)
            .unwrap_or_else(|error| panic!("could not read {fixture}: {error}"));
        let recorded = dump
            .lines()
            .find_map(|line| line.strip_prefix("# landaccesslist columns: "))
            .unwrap_or_else(|| panic!("{fixture} records no landaccesslist columns"));
        let head = PGSQL_INSERT_LAND_ACCESS
            .split_once('$')
            .map_or(PGSQL_INSERT_LAND_ACCESS, |(head, _)| head);
        let (list, _) = head
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once(')'))
            .unwrap_or_else(|| panic!("{PGSQL_INSERT_LAND_ACCESS} names no column list"));
        let listed: Vec<&str> = list
            .split(',')
            .map(|column| column.trim().trim_matches('"'))
            .collect();
        let want: Vec<&str> = recorded.split(',').map(str::trim).collect();
        assert_eq!(
            listed, want,
            "{PGSQL_INSERT_LAND_ACCESS} does not list the columns the pin's \
             PostgreSQL schema has"
        );
    }
}
