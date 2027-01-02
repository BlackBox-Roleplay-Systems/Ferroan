// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Scripted-object sets for the live grid harness (Q895, row P4.20d3c).
//!
//! A set is data under `fixtures/scripted-objects/<set>/`: one `set.json`
//! naming objects, and one `.lsl` file per script. Before the servers start,
//! [`install_region_store`] writes each object into a disposable copy of the
//! region's own store and [`install_assets`] writes each script's source into
//! the asset store that region really fetches from. Both writes are refused
//! with a named message when the row cannot be read back, so a set that was
//! asked for and cannot be served never reaches a region as a silent absence.
//!
//! # What the rows carry, and why those values
//!
//! Every column value here is taken from the pin's own read path, so a row the
//! harness writes is a row the pin can parse. The reader is
//! `SQLiteSimulationData.cs` 1740-1961 at Pin10 (`buildPrim`), and it casts
//! most columns with no NULL test at all:
//!
//! * `Text`, `Description`, `SitName`, `TouchName`, `CreatorID`, `OwnerID`,
//!   `GroupID`, `LastOwnerID`, every mask, every vector, every quaternion,
//!   `ClickAction`, `PayPrice`, `PayButton1..4`, `LoopedSound`,
//!   `LoopedSoundGain`, `CameraEyeOffset*`, `CameraAtOffset*`, `ForceMouselook`,
//!   `ScriptAccessPin`, `AllowedDrop`, `DieAtEdge`, `SalePrice`, `SaleType`,
//!   `Material`, `CollisionSound`, `CollisionSoundVolume`, `VolumeDetect`,
//!   `AttachedPos*`, `PhysicsShapeType`, `Density`, `GravityModifier`,
//!   `Friction`, `Restitution`, `PassTouches`, `PassCollisions`,
//!   `RotationAxisLocks`, `pseudocrc`, `standtarget*`, `sitactrange` and
//!   `RotationX/Y/Z/W` are each a bare `(String)`, `new UUID(...)`,
//!   `Convert.ToSingle` or `Convert.ToByte`, so none of them is ever NULL here.
//!   `LoadObjects` wraps `buildPrim` in a `try` and drops the whole prim when
//!   one cast throws, so one wrong type loses the object and its script with
//!   it. `Name` alone is NULL-tested (1744).
//! * `RezzerID` (1762), `SitTargetActive` (1812), `TextureAnimation` (1837),
//!   `ParticleSystem` (1839), `MediaURL` (1876), `DynAttrs` (1888),
//!   `KeyframeMotion` (1905), `Vehicle` (1923), `PhysInertia` (1931),
//!   `sopanims` (1939) and `linksetdata` (1952) are each read behind a NULL or
//!   empty test, so they are stored NULL and the pin takes its documented
//!   branch rather than a value this harness would have to invent. `StartStr`
//!   is not read by `buildPrim` at all and is stored NULL.
//! * `PositionX/Y/Z` is `SceneObjectPart.OffsetPosition` and
//!   `GroupPositionX/Y/Z` is its `GroupPosition` (1769-1778), so a root object
//!   stores the set's position in the group columns and zeroes in the offset
//!   columns.
//! * `ObjectFlags` carries the `Physics` (0x1) and `TemporaryOnRez`
//!   (0x20000000) bits the set names and **not** `Scripted` (0x40): the region
//!   adds that bit itself when it starts the script
//!   (`SceneObjectPartInventory.cs` 492 at Pin10) and clears it on the root
//!   while loading, so a stored bit would be a claim the load removes. The two
//!   bits and their names are Ferroan's own decode table at
//!   `crates/ferroan-scene/src/xml.rs` 1126-1159, which is the same `PrimFlags`
//!   the pin casts `ObjectFlags` to at `SQLiteSimulationData.cs` 1757.
//! * The expiry bit is `TemporaryOnRez`, not the next row down, `Temporary`
//!   (0x40000000). The pin reads `TemporaryOnRez` for
//!   `SceneObjectGroup.IsTemporary` (`SceneObjectGroup.cs` 526), for the
//!   `CleanTempObjects` sweep (`Scene.cs` 6022) and for a script's own
//!   `PRIM_TEMP_ON_REZ` (`LSL_Api.cs` 12153, reached through
//!   `GetEffectiveObjectFlags`, `SceneObjectPart.cs` 2645-2651); it reads
//!   `Temporary` in one place only, `SimulationDataService.StoreObject` 75,
//!   which skips *saving* an object carrying either bit. A stored `Temporary`
//!   therefore installs an object every reader calls permanent and whose script
//!   reports 0, which is what this harness used to write.
//! * A temporary object this harness installs is due for deletion the moment it
//!   loads, on C# and here alike, and the harness does not repair that. The
//!   store carries no expiry column: `m_expires` is set only by
//!   `SceneObjectPart.ResetExpire()` (`SceneObjectPart.cs` 2153-2156, a 600 s
//!   life), which `AddFlag` 2165-2166 and `FromXml` 2589-2590 call, and the DB
//!   load path calls neither - it assigns `Flags` through the property setter at
//!   1605-1614, which does not touch the expiry. So `Expires` is still
//!   `DateTime.MinValue` when `CleanTempObjects` 6022 tests
//!   `grp.RootPart.Expires <= now` and deletes the group. The set format keeps
//!   `temporary` because the bit is what a viewer and a script both read, and a
//!   run that witnesses one is a run inside that window.
//! * `PhysicsShapeType` is 0, `PhysShapeType.prim`, for every object, which is
//!   [`PHYS_SHAPE_PRIM`] and the pin's own default for a non-mesh shape
//!   (`DefaultPhysicsShapeType`, `SceneObjectPart.cs` 1857-1867). The enum is
//!   `prim = 0`, `none = 1`, `convex = 2`, `invalid = 255`
//!   (`ExtraPhysicsData.cs` 30-37 at Pin10, `prim` at 32 and `none` at 33), so
//!   1 is `none`: it makes `PhysicsCost` return 0 and `UsesComplexCost` return
//!   true (`SceneObjectPart.cs` 1874 and 1886-1887). C# never shows a stored
//!   `none` on a root, because `buildPrim` assigns the column through the
//!   `PhysicsShapeType` property (`SQLiteSimulationData.cs` 1898) and that
//!   setter replaces `none` with `DefaultPhysicsShapeType()` while the part is
//!   the root (`SceneObjectPart.cs` 1943-1944); `ApplyPhysics` repairs it again
//!   at 2342-2345 and `SceneObjectGroup.cs` 4739 says outright that root prims
//!   cannot have type `none`. Ferroan reads the column as stored, so a stored 1
//!   is what a script on the Ferroan arm reports and a stored 0 is what both
//!   arms report.
//! * `Shape` 0, `PCode` 9, `PathScaleX/Y` 100, `PathCurve` 16 and `ProfileCurve`
//!   1 are the values the committed prim store's own box root carries
//!   (`fixtures/prim-updates/scene.db`'s
//!   `65000000-0000-4000-8000-000000000007`), as is `LinkNumber` 1 for a root
//!   (`fixtures/seeded-sit/sit.sql`, which reads `LinkNumber` only on the child
//!   rows of a link order restore, `SQLiteSimulationData.cs` 713 and 821).
//! * The permission masks, `PayPrice`, `PayButton1..4`, `Material` and the
//!   colours are that same row's: OwnerMask 647168, NextOwnerMask 532480,
//!   GroupMask 0, EveryoneMask 0, BaseMask 647168, PayPrice -2, PayButton -2,
//!   Material 3, ColorA 255.
//! * `primshapes.Texture` and `.ExtraParams` are the 64 and 1 bytes the same
//!   committed store carries, which [`TEXTURE_ENTRY`] reproduces and a test
//!   re-reads from the fixture rather than trusting this comment. Both are cast
//!   unguarded at `buildShape` 2608-2610 (`(byte[])row["Texture"]`,
//!   `(byte[])row["ExtraParams"]`), so NULL throws and the prim is dropped;
//!   `MatOvrd` and `Media` are read behind a NULL test at 2612-2620 and are
//!   stored NULL. A shape row is optional - `LoadObjects` 646-655 falls back to
//!   `PrimitiveBaseShape.Default` with a warning when the row is missing - but
//!   without it the set's size would not reach the region, and the plate is 8 m
//!   across because the set says so.
//! * `primitems` follows the committed store's own LSL row
//!   (`fixtures/regionstore/objects.db`'s `c0000000-0000-0000-0000-000000000001`):
//!   `invType` 10, which is `InventoryType.LSL` and the only test
//!   `SceneObjectPartInventory.cs` 300 applies when it collects `m_scripts`,
//!   `assetType` 10 (`AssetType.LSLText`), all five permission columns
//!   2147483647, `flags` 0 - `ScriptCompileTargets.ViewerRuntime`
//!   (`ScriptCompileTarget.cs` 69) returns `null` for unspecified flags, so 0
//!   compiles on the server and not in a viewer - and `experienceID` the nil
//!   uuid, which `DBGuid.FromDB` (`DBGuids.cs` 42-53) accepts. `parentFolderID`
//!   is nil: `LoadItems` selects on `primID` alone, so the folder is carried and
//!   never read for a script.
//!
//! The columns are spelled out rather than copied from a template row the way
//! `fixtures/seeded-sit/sit.sql` does its `INSERT INTO prims SELECT`, because a
//! template only exists in one of the stores this harness can start from and
//! would carry that store's text, media and linkset values into an object the
//! set never described. `every_column_the_rows_carry_is_a_column_both_committed_
//! stores_have` compares each row's column list against `PRAGMA table_info` of
//! both committed stores instead, in order, so a schema change is caught.
//!
//! # The asset store
//!
//! The region fetches the script's source through its asset service at region
//! start (`SceneObjectPartInventory.cs` 533, `Utils.BytesToString(asset.Data)`),
//! before any agent arrives, and refuses an asset whose `Type` is not 10
//! (`PhloxScriptLoader.cs` 1175-1188). Which store that is depends on the run:
//! `--rust assets` moves `AssetServerURI` to `ferroan-robust`, which serves
//! `<root>/assets.db` (`grid.rs` 1364-1374 and 1536), and without it the
//! region keeps the published `AssetServerURI` naming Robust's private port,
//! whose `[AssetService]` opens `<root>/robust.db.assets` (`grid.rs` 486 and
//! 519-526). [`asset_store`] names the one a run uses and [`install_assets`]
//! writes to it, creating Robust's from `fixtures/db/sqlite/AssetStore.db` -
//! the store `crate::assets::seed_database` already seeds Robust from, and whose
//! `migrations` table reads `AssetStore` version 6, the pin's own current
//! version, so Robust opens it without migrating.
//!
//! # The witness
//!
//! [`Set::witnesses`] is what the bot waits for: one fixed line per script, said
//! from the script's `state_entry`, paired with the UUID of the object whose
//! script says it. A region starts its stored scripts before any agent is in the
//! region (`Scene.Inventory.cs` 64-84), so a line said only there is lost to a
//! bot that logs in afterwards; every script in a committed set therefore also
//! listens on channel 0 and says the same line again when it hears
//! [`ferroan_bot::scripted_objects::ASK`]. The bot's waiter is
//! `ferroan_bot::scripted_objects::witness`, which asks and names the pairs it
//! never heard.
//!
//! The pair is the evidence and not the text. `ChatModule.cs` 246 at Pin10 puts
//! the sending object's UUID in `ChatFromSimulator.chat_data.source_id`, so the
//! waiter matches sender and text together: a set copied so that one object says
//! another's line, or one whose falling script fails to compile while its plate
//! says both, is refused rather than reported as a pass. The loader still refuses
//! a witness line that *is* the ask, now as a check on the data rather than as
//! the guard it used to be, since the ask comes from the witness's own avatar and
//! can never carry an object's UUID. An object that is visible but whose script
//! did not start is a failure of this set-up and never a result of the test.
//!
//! The pair is also what makes a set reachable, because the set format accepts a
//! position anywhere in the home region and the pin bounds chat by distance.
//! `[Chat] say_distance` is 20 m (`WorldCommModule.cs` 103, read at 115, squared
//! at 125, applied to the ask at 737) and `ChatModule.cs` 47 carries the same
//! default for the reply, applied at 445-453; both bounds are three-dimensional.
//! An object standing further than that from where the region puts the avatar
//! would never hear the ask, so a set that placed one there was witnessed as a
//! failure of its own set-up. [`Set::witnesses`] therefore carries each object's
//! position beside its line and the waiter walks to the ones that stay silent,
//! asking again on landing and putting the avatar back where the region put it
//! before it logs out.
//!
//! # The later way
//!
//! A bot that rezzes an object and puts a script into it through the viewer's
//! own messages would be the more real way, because it would exercise the rez
//! path and not only the load path. Ferroan has no handler for `RezScript` yet,
//! so that way is named here and not built.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
// `Row as _` and not `Row`: this module has its own `Row`, and sqlx's trait is
// only needed in scope for its `try_get` method.
use sqlx::{Connection, Row as _, SqliteConnection, sqlite::SqliteConnectOptions};
use uuid::Uuid;

/// The folder the sets live in, one folder per set, under `fixtures/`.
const FOLDER: &str = "fixtures/scripted-objects";

/// The bytes one `set.json` read may hold, under `live.scripted-set-bytes`.
const SET_BYTES: u64 = 64 * 1024;
/// How many objects one set may name, under `live.scripted-objects`.
const OBJECTS: u64 = 32;
/// How many scripts one object may name, under `live.scripted-scripts`.
const SCRIPTS: u64 = 8;
/// One fixed-text field's bytes - an object name, a script name or a witness
/// line - under `live.scripted-name-bytes`.
const NAME_BYTES: u64 = 128;
/// One `.lsl` file's bytes, under `live.scripted-source-bytes`.
const SOURCE_BYTES: u64 = 256 * 1024;

/// `AssetType.LSLText`. It is the only type `PhloxScriptLoader.cs` 1175-1188 at
/// Pin10 accepts, and `AssetType.LSLScript` does not exist in the pin.
const ASSET_TYPE_LSL_TEXT: i64 = 10;
/// `InventoryType.LSL`. It is the only type
/// `SceneObjectPartInventory.cs` 300 at Pin10 collects into `m_scripts`.
const INVENTORY_TYPE_LSL: i64 = 10;
/// `PrimFlags.Physics`, the same `PrimFlags` the pin casts `ObjectFlags` to at
/// `SQLiteSimulationData.cs` 1757 and Ferroan decodes at
/// `crates/ferroan-scene/src/xml.rs` 1127.
const FLAG_PHYSICS: i64 = 0x1;
/// `PhysShapeType.prim`, `ExtraPhysicsData.cs` 32 at Pin10, and what
/// `DefaultPhysicsShapeType()` (`SceneObjectPart.cs` 1857-1867, `prim` at 1864)
/// returns for a shape that is not a mesh. `none` is 1, so storing 1 would store
/// the pin's "no physics shape" and C# would only ever show 0 because its own
/// loader repairs a root's `none` (`SceneObjectPart.cs` 1943-1944).
const PHYS_SHAPE_PRIM: i64 = 0;
/// `PrimFlags.TemporaryOnRez`, the same table's 0x20000000 row,
/// `crates/ferroan-scene/src/xml.rs` 1156. This is the bit the pin reads for a
/// temporary object in all three places that matter: `SceneObjectGroup.IsTemporary`
/// (`SceneObjectGroup.cs` 526), the expiry sweep `Scene.CleanTempObjects`
/// (`Scene.cs` 6022) and the script's own `PRIM_TEMP_ON_REZ`
/// (`LSL_Api.cs` 12153). `PrimFlags.Temporary` is the next row down, 0x40000000
/// (`crates/ferroan-scene/src/xml.rs` 1157), and nothing in the pin's load or
/// script path reads it for an object a region loaded from the store:
/// `SimulationDataService.cs` 75 tests it only when deciding whether a *saved*
/// object is temporary enough to skip.
const FLAG_TEMPORARY_ON_REZ: i64 = 0x2000_0000;
/// The creation date the committed stores carry for their seeded parts.
const CREATION_DATE: i64 = 1_700_000_000;
/// The committed asset store, which `crate::assets::seed_database` already
/// seeds C# Robust from. Its `migrations` table reads `AssetStore` version 6.
const ASSET_STORE_FIXTURE: &str = "fixtures/db/sqlite/AssetStore.db";
/// The two committed region stores each row's column list is checked against.
/// `objects.db` is the store the Ferroan arm copies and `scene.db` the one the
/// prim-fixture arm copies, so the check says the columns a row carries are the
/// columns either store has, in the same order.
///
/// Test-only, and gated so: the install writes the columns and never reads a
/// fixture's list back, so the plain binary build has no use for it and an
/// ungated declaration is a dead-code warning there rather than here.
#[cfg(test)]
const STORE_FIXTURES: [&str; 2] = [
    "fixtures/regionstore/objects.db",
    "fixtures/prim-updates/scene.db",
];
/// The committed prim store row [`TEXTURE_ENTRY`] is read from, and the test
/// that re-reads it. Test-only for the same reason as [`STORE_FIXTURES`].
#[cfg(test)]
const SHAPE_SOURCE: (&str, &str) = (
    "fixtures/prim-updates/scene.db",
    "65000000-0000-4000-8000-000000000007",
);

/// Where the set the harness was asked for lives.
fn set_dir(name: &str) -> PathBuf {
    crate::repo_root().join(FOLDER).join(name)
}

/// One object of a set, with every id parsed and every source read.
#[derive(Debug)]
pub(crate) struct Object {
    pub id: Uuid,
    pub name: String,
    /// The object's position in the region, stored in the `GroupPosition*`
    /// columns; `PositionX/Y/Z` is the offset from the group origin and stays 0
    /// for a root.
    pub position: [f32; 3],
    pub size: [f32; 3],
    pub owner: Uuid,
    pub physics: bool,
    pub temporary: bool,
    pub scripts: Vec<Script>,
}

/// One script of a set: an inventory item and the asset that carries its source.
#[derive(Debug)]
pub(crate) struct Script {
    pub name: String,
    pub item: Uuid,
    pub asset: Uuid,
    /// The fixed line the script says from `state_entry`, and the line the bot's
    /// waiter waits for.
    pub witness: String,
    /// The bytes of the `.lsl` file, which is what the asset's `Data` column
    /// carries: `Utils.BytesToString(asset.Data)` decodes it as text at
    /// `SceneObjectPartInventory.cs` 553 at Pin10.
    pub source: Vec<u8>,
}

/// One scripted-object set.
#[derive(Debug)]
pub(crate) struct Set {
    pub objects: Vec<Object>,
}

impl Set {
    /// What the bot's waiter must hear, in the order the set names them: one
    /// entry per script, carrying its line, the UUID of the object whose script
    /// says it, and where that object stands.
    ///
    /// The UUID is the pair's other half. `ChatModule.cs` 246 at Pin10 sends an
    /// object's chat with the object's own UUID as its sender, so the waiter can
    /// tell one script's line from another's and from a line said by an object
    /// the set does not name. A repeat is refused anywhere in the set and not
    /// only between objects — `load_dir` keeps one `witnesses` set for the whole
    /// set (426), and the refusal at 492-498 names two scripts rather than two
    /// objects — so the line already names one script and the UUID is about the
    /// sender: it is what stops a line heard from an object the set does not name
    /// standing in for one it does.
    ///
    /// The position is what makes the pair reachable. The set format accepts a
    /// position anywhere in the home region and the pin bounds chat by distance
    /// — `[Chat] say_distance`, 20 m at `WorldCommModule.cs` 103 for the ask and
    /// `ChatModule.cs` 47 for the reply, both applied as squared three-dimensional
    /// distances at `WorldCommModule.cs` 737 and `ChatModule.cs` 451 — so an
    /// object standing further than that from where the region puts the avatar
    /// would never hear the ask. The waiter walks to it, and this is the place to
    /// walk to: the same region-local coordinate the installer stores in the
    /// `GroupPosition*` columns.
    pub fn witnesses(&self) -> Vec<ferroan_bot::scripted_objects::Expected> {
        let mut out = Vec::new();
        for object in &self.objects {
            for script in &object.scripts {
                out.push(ferroan_bot::scripted_objects::Expected {
                    object: object.id,
                    line: script.witness.clone(),
                    position: object.position,
                });
            }
        }
        out
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSet {
    objects: Vec<RawObject>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawObject {
    id: String,
    name: String,
    position: [f32; 3],
    size: [f32; 3],
    owner: String,
    physics: bool,
    temporary: bool,
    scripts: Vec<RawScript>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScript {
    name: String,
    source: String,
    item: String,
    asset: String,
    witness: String,
}

/// Read `fixtures/scripted-objects/<name>/set.json` and everything it names.
pub(crate) fn load(name: &str) -> Result<Set, String> {
    load_dir(&set_dir(name), name)
}

/// The same read from a folder of the caller's choosing, which is what lets a
/// test drive every refusal below without writing into the committed fixtures.
///
/// Every bound is charged before the value it bounds is used, and every refusal
/// names the set, the field and the bound. The set is data the operator named
/// on the command line, so it is outside input like a packet is.
fn load_dir(dir: &Path, name: &str) -> Result<Set, String> {
    let route = format!("the scripted-object set {name}");
    let path = dir.join("set.json");
    let bytes = read_bounded(
        &path,
        SET_BYTES,
        ferroan_diag::LIVE_SCRIPTED_SET_BYTES,
        &route,
    )?;
    let text = std::str::from_utf8(&bytes).map_err(|error| {
        format!(
            "{}: {route}'s set.json is not UTF-8: {error}",
            path.display()
        )
    })?;
    let raw: RawSet = serde_json::from_str(text)
        .map_err(|error| format!("{}: {route}'s set.json: {error}", path.display()))?;
    if raw.objects.is_empty() {
        return Err(format!("{route} names no objects"));
    }
    if raw.objects.len() as u64 > OBJECTS {
        ferroan_diag::refuse(
            ferroan_diag::LIVE_SCRIPTED_OBJECTS,
            ferroan_diag::Kind::Hard,
            OBJECTS,
            raw.objects.len() as u64,
            &route,
        );
        return Err(format!(
            "{route} names {} objects, past the {} bound of {OBJECTS}",
            raw.objects.len(),
            ferroan_diag::LIVE_SCRIPTED_OBJECTS
        ));
    }
    let mut objects = Vec::with_capacity(raw.objects.len());
    let mut ids: BTreeSet<Uuid> = BTreeSet::new();
    let mut items: BTreeSet<Uuid> = BTreeSet::new();
    let mut assets: BTreeSet<Uuid> = BTreeSet::new();
    let mut witnesses: BTreeSet<String> = BTreeSet::new();
    for (index, raw) in raw.objects.into_iter().enumerate() {
        let here = format!("{route}, object {index}");
        let id = parse_uuid(&here, "id", &raw.id)?;
        if !ids.insert(id) {
            return Err(format!("{here}: id {id} is named twice in the set"));
        }
        plain(&here, "name", &raw.name, NAME_BYTES)?;
        finite(&here, "position", &raw.position)?;
        finite(&here, "size", &raw.size)?;
        if raw.size.iter().any(|side| *side <= 0.0) {
            return Err(format!(
                "{here}: size must be greater than zero on every side"
            ));
        }
        let owner = owner(&here, &raw.owner)?;
        if raw.scripts.is_empty() {
            return Err(format!(
                "{here}: an object with no script witnesses nothing"
            ));
        }
        if raw.scripts.len() as u64 > SCRIPTS {
            ferroan_diag::refuse(
                ferroan_diag::LIVE_SCRIPTED_SCRIPTS,
                ferroan_diag::Kind::Hard,
                SCRIPTS,
                raw.scripts.len() as u64,
                &here,
            );
            return Err(format!(
                "{here} names {} scripts, past the {} bound of {SCRIPTS}",
                raw.scripts.len(),
                ferroan_diag::LIVE_SCRIPTED_SCRIPTS
            ));
        }
        let mut scripts = Vec::with_capacity(raw.scripts.len());
        for (script_index, raw) in raw.scripts.into_iter().enumerate() {
            let there = format!("{here}, script {script_index}");
            plain(&there, "name", &raw.name, NAME_BYTES)?;
            let item = parse_uuid(&there, "item", &raw.item)?;
            if !items.insert(item) {
                return Err(format!("{there}: item id {item} is named twice in the set"));
            }
            let asset = parse_uuid(&there, "asset", &raw.asset)?;
            if !assets.insert(asset) {
                return Err(format!(
                    "{there}: asset id {asset} is named twice in the set"
                ));
            }
            plain(&there, "witness", &raw.witness, NAME_BYTES)?;
            // The question and the answer must not be the same words. `witness`
            // posts [`ferroan_bot::scripted_objects::ASK`] on channel 0 and then
            // counts every heard chat whose text is one of the set's lines, so a
            // set whose witness line *is* the ask would let the bot match its own
            // outbound question as an answer and report every line heard with no
            // script started - which is the one failure the witness exists to
            // catch, and a source that contains the ask trivially contains its
            // own witness line, so the committed-set test could not see it
            // either. Refused here rather than left to the three committed sets.
            if raw.witness == ferroan_bot::scripted_objects::ASK {
                return Err(format!(
                    "{there}: the witness line is the ask itself, {:?}, so the bot would count \
                     its own question as an answer and report a set whose scripts never started",
                    raw.witness
                ));
            }
            if !witnesses.insert(raw.witness.clone()) {
                return Err(format!(
                    "{there}: the witness line {:?} is named by two scripts, so a missing \
                     line could not name the script that did not start",
                    raw.witness
                ));
            }
            let source = source_file(dir, &there, &raw.source)?;
            scripts.push(Script {
                name: raw.name,
                item,
                asset,
                witness: raw.witness,
                source,
            });
        }
        objects.push(Object {
            id,
            name: raw.name,
            position: raw.position,
            size: raw.size,
            owner,
            physics: raw.physics,
            temporary: raw.temporary,
            scripts,
        });
    }
    Ok(Set { objects })
}

/// The owner a set names: one of the harness's two test accounts by name, or a
/// uuid. The two accounts are the ones the harness logs in, so an object they
/// own is one `CanRunScript` (`PermissionsModule.cs` 1836-1873 at Pin10) admits
/// through `part.OwnerID == ldata.OwnerID`; any other owner depends on the
/// region's parcel carrying `AllowOtherScripts`, which the harness does not set.
fn owner(where_: &str, value: &str) -> Result<Uuid, String> {
    match value {
        "estate" => parse_uuid(where_, "owner", crate::live::ESTATE_OWNER),
        "chat" => parse_uuid(where_, "owner", crate::live::CHAT_USER),
        other => parse_uuid(where_, "owner", other),
    }
}

fn parse_uuid(where_: &str, field: &str, value: &str) -> Result<Uuid, String> {
    Uuid::parse_str(value)
        .map_err(|error| format!("{where_}: {field} {value:?} is not a uuid: {error}"))
}

/// One fixed-text field: non-empty, inside the bound, and free of the control
/// characters a SQL literal or a chat line could not carry.
fn plain(where_: &str, field: &str, value: &str, cap: u64) -> Result<(), String> {
    if value.is_empty() {
        return Err(format!("{where_}: {field} is empty"));
    }
    if value.len() as u64 > cap {
        ferroan_diag::refuse(
            ferroan_diag::LIVE_SCRIPTED_NAME_BYTES,
            ferroan_diag::Kind::Hard,
            cap,
            value.len() as u64,
            where_,
        );
        return Err(format!(
            "{where_}: {field} holds {} bytes, past the {} bound of {cap}",
            value.len(),
            ferroan_diag::LIVE_SCRIPTED_NAME_BYTES
        ));
    }
    if value.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}') {
        return Err(format!("{where_}: {field} holds a control character"));
    }
    Ok(())
}

fn finite(where_: &str, field: &str, values: &[f32; 3]) -> Result<(), String> {
    if values.iter().any(|value| !value.is_finite()) {
        return Err(format!(
            "{where_}: {field} holds a value that is not finite"
        ));
    }
    Ok(())
}

/// One `.lsl` file the set names. The name is a file name and not a path: it is
/// joined to the set's own folder, and the join is then resolved and required to
/// land inside that folder, so a name carrying a separator is refused before the
/// join and a link inside the folder that points out of it is refused after it.
fn source_file(dir: &Path, where_: &str, name: &str) -> Result<Vec<u8>, String> {
    plain(where_, "source", name, NAME_BYTES)?;
    if !name.ends_with(".lsl") {
        return Err(format!("{where_}: source {name:?} is not a .lsl file"));
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!("{where_}: source {name:?} is not a file name"));
    }
    let path = dir.join(name);
    // The lexical `starts_with` a name without a separator always satisfies is
    // not the check that binds; the resolved path is, because that is where a
    // symlink inside a set folder would show. A source that is not there is left
    // to `read_bounded`, which owns the not-found refusal, so only what exists
    // is resolved here and any other failure to resolve is a refusal and not a
    // skip.
    match fs::canonicalize(&path) {
        Ok(resolved) => {
            let folder = fs::canonicalize(dir).map_err(|error| {
                format!("{where_}: the set's folder could not be resolved: {error}")
            })?;
            if !resolved.starts_with(&folder) {
                return Err(format!("{where_}: source {name:?} leaves the set's folder"));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "{where_}: source {name:?} could not be resolved: {error}"
            ));
        }
    }
    read_bounded(
        &path,
        SOURCE_BYTES,
        ferroan_diag::LIVE_SCRIPTED_SOURCE_BYTES,
        where_,
    )
}

/// One bounded read. `take` reads at most one byte past the bound, so an
/// oversized file costs that byte and a refusal and not an allocation of the
/// whole file, and the refusal leaves this id's readout through `ferroan_diag`.
fn read_bounded(path: &Path, cap: u64, id: &'static str, route: &str) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let declared = file.metadata().map(|meta| meta.len()).unwrap_or(u64::MAX);
    let mut bytes: Vec<u8> = Vec::new();
    let mut take = (&mut file).take(cap + 1);
    take.read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > cap {
        let observed = declared.max(bytes.len() as u64);
        ferroan_diag::refuse(id, ferroan_diag::Kind::Hard, cap, observed, route);
        return Err(format!(
            "{} holds {observed} bytes, past the {id} bound of {cap}",
            path.display()
        ));
    }
    Ok(bytes)
}

/// Which store serves this run's assets, and whether the harness has to create
/// it. `--rust assets` moves the regions' `AssetServerURI` to `ferroan-robust`,
/// which serves `<root>/assets.db`; without it the published `AssetServerURI`
/// names Robust's private port and its `[AssetService]` opens
/// `<root>/robust.db.assets`.
#[derive(Debug)]
pub(crate) enum AssetStore {
    /// `ferroan-robust` under `--rust assets`. The file already exists: the run
    /// copied the seeded asset database to it (`grid.rs` 1364-1374).
    Rust(PathBuf),
    /// C# Robust. The file may not exist yet, and is created from the committed
    /// asset store so Robust opens it at the pin's own migration version.
    Robust { path: PathBuf, create_from: PathBuf },
}

impl AssetStore {
    pub fn path(&self) -> &Path {
        match self {
            AssetStore::Rust(path) => path,
            AssetStore::Robust { path, .. } => path,
        }
    }
}

/// Name the store a run's regions fetch script sources from.
pub(crate) fn asset_store(root: &Path, rust_assets: bool) -> AssetStore {
    if rust_assets {
        AssetStore::Rust(root.join("assets.db"))
    } else {
        AssetStore::Robust {
            path: root.join("robust.db.assets"),
            create_from: crate::repo_root().join(ASSET_STORE_FIXTURE),
        }
    }
}

/// One column value of one row.
#[derive(Debug)]
enum Value {
    Text(String),
    Int(i64),
    Float(f64),
    Blob(Vec<u8>),
    Null,
}

/// One row of one table, as column and value pairs.
///
/// Pairs rather than a positional array, because the column list is emitted
/// with the values from the same vector: a test can then compare the names
/// against `PRAGMA table_info` of both committed stores in order, which is the
/// check that catches a column added, dropped or reordered, and a length check
/// cannot.
#[derive(Debug, Default)]
struct Row(Vec<(&'static str, Value)>);

impl Row {
    fn text(&mut self, column: &'static str, value: &str) {
        self.0.push((column, Value::Text(value.to_owned())));
    }

    fn int(&mut self, column: &'static str, value: i64) {
        self.0.push((column, Value::Int(value)));
    }

    fn float(&mut self, column: &'static str, value: f32) {
        self.0.push((column, Value::Float(f64::from(value))));
    }

    fn blob(&mut self, column: &'static str, bytes: &[u8]) {
        self.0.push((column, Value::Blob(bytes.to_vec())));
    }

    fn null(&mut self, column: &'static str) {
        self.0.push((column, Value::Null));
    }

    fn columns(&self) -> Vec<&'static str> {
        self.0.iter().map(|(name, _)| *name).collect()
    }
}

/// The `prims` row one object of a set becomes, in `PRAGMA table_info(prims)`
/// order.
fn prim_row(object: &Object, region: &Uuid) -> Row {
    let id = object.id.to_string();
    let owner = object.owner.to_string();
    let nil = Uuid::nil().to_string();
    let mut flags: i64 = 0;
    if object.physics {
        flags |= FLAG_PHYSICS;
    }
    if object.temporary {
        flags |= FLAG_TEMPORARY_ON_REZ;
    }
    let mut row = Row::default();
    // A root is the row whose `UUID` and `SceneGroupID` are equal, which is the
    // test `LoadObjects` 641 applies before it builds a group.
    row.text("UUID", &id);
    row.text("RegionUUID", &region.to_string());
    row.int("CreationDate", CREATION_DATE);
    row.text("Name", &object.name);
    row.text("SceneGroupID", &id);
    row.text("Text", "");
    row.text("Description", "");
    row.text("SitName", "");
    row.text("TouchName", "");
    row.text("CreatorID", &owner);
    row.text("OwnerID", &owner);
    row.text("GroupID", &nil);
    row.text("LastOwnerID", &owner);
    row.int("OwnerMask", 647_168);
    row.int("NextOwnerMask", 532_480);
    row.int("GroupMask", 0);
    row.int("EveryoneMask", 0);
    row.int("BaseMask", 647_168);
    // `PositionX/Y/Z` is `OffsetPosition` and the group columns are the
    // object's own position, so a root stores the set's position once.
    row.float("PositionX", 0.0);
    row.float("PositionY", 0.0);
    row.float("PositionZ", 0.0);
    row.float("GroupPositionX", object.position[0]);
    row.float("GroupPositionY", object.position[1]);
    row.float("GroupPositionZ", object.position[2]);
    for column in [
        "VelocityX",
        "VelocityY",
        "VelocityZ",
        "AngularVelocityX",
        "AngularVelocityY",
        "AngularVelocityZ",
        "AccelerationX",
        "AccelerationY",
        "AccelerationZ",
    ] {
        row.float(column, 0.0);
    }
    row.float("RotationX", 0.0);
    row.float("RotationY", 0.0);
    row.float("RotationZ", 0.0);
    row.float("RotationW", 1.0);
    // `Scripted` (0x40) is not here: the region adds it at
    // `SceneObjectPartInventory.cs` 492 when it starts the script.
    row.int("ObjectFlags", flags);
    row.float("SitTargetOffsetX", 0.0);
    row.float("SitTargetOffsetY", 0.0);
    row.float("SitTargetOffsetZ", 0.0);
    row.float("SitTargetOrientW", 1.0);
    row.float("SitTargetOrientX", 0.0);
    row.float("SitTargetOrientY", 0.0);
    row.float("SitTargetOrientZ", 0.0);
    row.int("ColorR", 0);
    row.int("ColorG", 0);
    row.int("ColorB", 0);
    row.int("ColorA", 255);
    row.int("ClickAction", 0);
    row.int("PayPrice", -2);
    row.int("PayButton1", -2);
    row.int("PayButton2", -2);
    row.int("PayButton3", -2);
    row.int("PayButton4", -2);
    // A nil sound is a valid uuid and reads as "no looped sound" at 1830-1835.
    row.text("LoopedSound", &nil);
    row.float("LoopedSoundGain", 0.0);
    row.null("TextureAnimation");
    row.null("ParticleSystem");
    row.float("OmegaX", 0.0);
    row.float("OmegaY", 0.0);
    row.float("OmegaZ", 0.0);
    row.float("CameraEyeOffsetX", 0.0);
    row.float("CameraEyeOffsetY", 0.0);
    row.float("CameraEyeOffsetZ", 0.0);
    row.float("CameraAtOffsetX", 0.0);
    row.float("CameraAtOffsetY", 0.0);
    row.float("CameraAtOffsetZ", 0.0);
    row.int("ForceMouselook", 0);
    row.int("ScriptAccessPin", 0);
    row.int("AllowedDrop", 0);
    row.int("DieAtEdge", 0);
    row.int("SalePrice", 0);
    row.int("SaleType", 0);
    row.int("Material", 3);
    row.text("CollisionSound", &nil);
    row.float("CollisionSoundVolume", 0.0);
    row.int("VolumeDetect", 0);
    row.null("MediaURL");
    row.null("DynAttrs");
    // 0 is `PhysShapeType.prim`, the pin's own default for a box root; 1 is
    // `none`. Both names are `ExtraPhysicsData.cs` 32-33 at Pin10.
    row.int("PhysicsShapeType", PHYS_SHAPE_PRIM);
    row.float("Density", 1000.0);
    row.float("GravityModifier", 1.0);
    row.float("Friction", 0.6);
    row.float("Restitution", 0.5);
    row.null("KeyframeMotion");
    row.float("AttachedPosX", 0.0);
    row.float("AttachedPosY", 0.0);
    row.float("AttachedPosZ", 0.0);
    row.int("PassTouches", 0);
    row.int("PassCollisions", 0);
    row.null("Vehicle");
    row.int("RotationAxisLocks", 0);
    row.null("RezzerID");
    row.null("PhysInertia");
    row.float("standtargetx", 0.0);
    row.float("standtargety", 0.0);
    row.float("standtargetz", 0.0);
    row.float("sitactrange", 0.0);
    row.int("pseudocrc", 0);
    row.null("sopanims");
    row.null("linksetdata");
    row.null("StartStr");
    row.null("SitTargetActive");
    row.int("LinkNumber", 1);
    row
}

/// The `primshapes` row one object becomes. `Texture` and `ExtraParams` are the
/// bytes the committed prim store carries for its own box root: `buildShape`
/// 2608 and 2610 cast both with `(byte[])`, so a NULL throws and `LoadObjects`
/// drops the prim with it. `MatOvrd` and `Media` are read behind a NULL test at
/// 2612-2620 and are stored NULL.
fn shape_row(object: &Object) -> Row {
    let mut row = Row::default();
    row.text("UUID", &object.id.to_string());
    // 0 is `PrimitiveType.Box`, the shape the committed store's parts carry.
    row.int("Shape", 0);
    row.float("ScaleX", object.size[0]);
    row.float("ScaleY", object.size[1]);
    row.float("ScaleZ", object.size[2]);
    row.int("PCode", 9);
    row.int("PathBegin", 0);
    row.int("PathEnd", 0);
    row.int("PathScaleX", 100);
    row.int("PathScaleY", 100);
    row.int("PathShearX", 0);
    row.int("PathShearY", 0);
    row.int("PathSkew", 0);
    row.int("PathCurve", 16);
    row.int("PathRadiusOffset", 0);
    row.int("PathRevolutions", 0);
    row.int("PathTaperX", 0);
    row.int("PathTaperY", 0);
    row.int("PathTwist", 0);
    row.int("PathTwistBegin", 0);
    row.int("ProfileBegin", 0);
    row.int("ProfileEnd", 0);
    row.int("ProfileCurve", 1);
    row.int("ProfileHollow", 0);
    row.blob("Texture", &TEXTURE_ENTRY);
    row.blob("ExtraParams", &EXTRA_PARAMS);
    row.int("State", 0);
    row.null("Media");
    row.int("LastAttachPoint", 0);
    row.null("MatOvrd");
    row
}

/// The texture entry bytes the committed prim store's box root carries.
///
/// `buildShape` stores this as an opaque `byte[]` and never decodes it, so its
/// length is not what makes the row load; what makes it the right value is that
/// it is a real entry a C# region already serves, and that
/// `the_texture_entry_is_the_bytes_the_committed_prim_store_carries` re-reads
/// it from the fixture instead of trusting this literal.
const TEXTURE_ENTRY: [u8; 64] = [
    0x89, 0x55, 0x67, 0x47, 0x24, 0xCB, 0x43, 0xED, 0x92, 0x0B, 0x47, 0xCA, 0xED, 0x15, 0x46, 0x5F,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3F, 0x00, 0x00, 0x00, 0x80, 0x3F, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// The extra-params byte the same row carries.
const EXTRA_PARAMS: [u8; 1] = [0x00];

/// The `primitems` row one script becomes. The values follow the committed
/// store's own LSL row, `fixtures/regionstore/objects.db`'s
/// `c0000000-0000-0000-0000-000000000001`.
fn item_row(object: &Object, script: &Script) -> Row {
    let owner = object.owner.to_string();
    let nil = Uuid::nil().to_string();
    let mut row = Row::default();
    row.text("itemID", &script.item.to_string());
    row.text("primID", &object.id.to_string());
    row.text("assetID", &script.asset.to_string());
    // The folder the item sits in. `LoadItems` selects on `primID` alone, so
    // the folder is carried and not read for a script.
    row.text("parentFolderID", &nil);
    row.int("invType", INVENTORY_TYPE_LSL);
    row.int("assetType", ASSET_TYPE_LSL_TEXT);
    row.text("name", &script.name);
    row.text("description", "");
    row.int("creationDate", CREATION_DATE);
    row.text("creatorID", &owner);
    row.text("ownerID", &owner);
    row.text("lastOwnerID", &owner);
    row.text("groupID", &nil);
    // All five permission columns carry every bit, as the committed store's own
    // script row does, so `CanRunScript` reads a permissive item and not a
    // zeroed one.
    row.int("nextPermissions", i64::from(i32::MAX));
    row.int("currentPermissions", i64::from(i32::MAX));
    row.int("basePermissions", i64::from(i32::MAX));
    row.int("everyonePermissions", i64::from(i32::MAX));
    row.int("groupPermissions", i64::from(i32::MAX));
    // 0 leaves `ScriptCompileTargets.ViewerRuntime` (`ScriptCompileTarget.cs`
    // 69) at `null`, so the script compiles on the server.
    row.int("flags", 0);
    row.text("experienceID", &nil);
    row
}

/// The `assets` row one script's source becomes.
fn asset_row(script: &Script, owner: &Uuid) -> Row {
    let mut row = Row::default();
    row.text("UUID", &script.asset.to_string());
    row.text("Name", &script.name);
    row.text("Description", "");
    row.int("Type", ASSET_TYPE_LSL_TEXT);
    row.int("Local", 0);
    row.int("Temporary", 0);
    row.int("asset_flags", 0);
    row.text("CreatorID", &owner.to_string());
    row.blob("Data", &script.source);
    row
}

/// Write every object of a set, its shape and its script items into the region
/// store at `db`, under `region`'s id. The store is the run's own copy: the
/// committed fixtures are never written.
///
/// The rows are refused, before anything is written, when an id the set names is
/// already in the store, so a set cannot quietly replace a part another fixture
/// put there. After the write every id is read back and the call refuses if any
/// is missing.
pub(crate) fn install_region_store(db: &Path, set: &Set, region: &Uuid) -> Result<(), String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not build a runtime for {}: {error}", db.display()))?
        .block_on(install_region_store_at(db, set, region))
}

async fn install_region_store_at(db: &Path, set: &Set, region: &Uuid) -> Result<(), String> {
    let mut conn = open(db).await?;
    let route = format!("the region store {}", db.display());
    let prims: Vec<String> = set.objects.iter().map(|o| o.id.to_string()).collect();
    let items: Vec<String> = set
        .objects
        .iter()
        .flat_map(|o| o.scripts.iter().map(|s| s.item.to_string()))
        .collect();
    refuse_taken(&mut conn, "prims", "UUID", &prims, &route).await?;
    refuse_taken(&mut conn, "primshapes", "UUID", &prims, &route).await?;
    refuse_taken(&mut conn, "primitems", "itemID", &items, &route).await?;
    for object in &set.objects {
        apply(
            &mut conn,
            &insert_sql("prims", &prim_row(object, region))?,
            &route,
        )
        .await?;
        apply(
            &mut conn,
            &insert_sql("primshapes", &shape_row(object))?,
            &route,
        )
        .await?;
        for script in &object.scripts {
            apply(
                &mut conn,
                &insert_sql("primitems", &item_row(object, script))?,
                &route,
            )
            .await?;
        }
    }
    for object in &set.objects {
        let id = object.id.to_string();
        require_row(&mut conn, "prims", "UUID", &id, &route).await?;
        require_row(&mut conn, "primshapes", "UUID", &id, &route).await?;
        for script in &object.scripts {
            require_row(
                &mut conn,
                "primitems",
                "itemID",
                &script.item.to_string(),
                &route,
            )
            .await?;
        }
    }
    close(conn, db).await
}

/// Write every script's source into the asset store at `store`, creating a
/// Robust store from the committed asset store when it is not there yet.
///
/// This is the write the brief's refusal is about: a set was asked for, and if
/// its asset cannot be served the run stops here with the store's path and the
/// asset id named, rather than reaching a region that would log "asset ID ...
/// could not be found" and start no script.
///
/// The same promise `install_region_store` makes holds here: an asset id the set
/// names is refused before anything is written when the store already holds it,
/// so a set cannot quietly replace an asset the served library carries.
pub(crate) fn install_assets(store: &AssetStore, set: &Set) -> Result<(), String> {
    let path = store.path();
    if let AssetStore::Robust {
        path: target,
        create_from,
    } = store
        && !target.is_file()
    {
        if !create_from.is_file() {
            return Err(format!(
                "the asset store {} does not exist and {} is missing to create it from",
                target.display(),
                create_from.display()
            ));
        }
        fs::copy(create_from, target).map_err(|error| {
            format!(
                "could not create {} from {}: {error}",
                target.display(),
                create_from.display()
            )
        })?;
    }
    if !path.is_file() {
        return Err(format!("the asset store {} does not exist", path.display()));
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not build a runtime for {}: {error}", path.display()))?
        .block_on(install_assets_at(path, set))
}

async fn install_assets_at(db: &Path, set: &Set) -> Result<(), String> {
    let mut conn = open(db).await?;
    let route = format!("the asset store {}", db.display());
    let assets: Vec<String> = set
        .objects
        .iter()
        .flat_map(|o| o.scripts.iter().map(|s| s.asset.to_string()))
        .collect();
    // Both stores this writes into are copies of a committed library the run
    // serves, so an id the set names can already be in it. Replacing that row
    // would leave `require_asset` passing on the set's own type and length while
    // the library lost an asset another fixture served from.
    refuse_taken(&mut conn, "assets", "UUID", &assets, &route).await?;
    for object in &set.objects {
        for script in &object.scripts {
            apply(
                &mut conn,
                &insert_sql("assets", &asset_row(script, &object.owner))?,
                &route,
            )
            .await?;
        }
    }
    for object in &set.objects {
        for script in &object.scripts {
            require_asset(
                &mut conn,
                &script.asset.to_string(),
                script.source.len(),
                &route,
            )
            .await?;
        }
    }
    close(conn, db).await
}

/// Refuse when the store already holds one of `ids` under `key`.
async fn refuse_taken(
    conn: &mut SqliteConnection,
    table: &str,
    key: &str,
    ids: &[String],
    route: &str,
) -> Result<(), String> {
    if ids.is_empty() {
        return Ok(());
    }
    let table = check_name(table)?;
    let key = check_name(key)?;
    let mut list = String::new();
    for (index, id) in ids.iter().enumerate() {
        if index > 0 {
            list.push_str(", ");
        }
        list.push_str(&quoted(id)?);
    }
    let sql = format!("SELECT {key} FROM {table} WHERE {key} IN ({list})");
    let rows = sqlx::query(&sql)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| format!("{route}: could not read {table}: {error}"))?;
    if let Some(row) = rows.first() {
        let first = row
            .try_get::<String, _>(0)
            .map_err(|error| format!("{route}: could not decode {table}.{key}: {error}"))?;
        return Err(format!(
            "{route}: {table} already holds {key} {first}, so the set would replace a row \
             another fixture put there"
        ));
    }
    Ok(())
}

/// Refuse when `key = id` is not in the store after the write.
async fn require_row(
    conn: &mut SqliteConnection,
    table: &str,
    key: &str,
    id: &str,
    route: &str,
) -> Result<(), String> {
    let table = check_name(table)?;
    let key = check_name(key)?;
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE {key} = ?");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(|error| format!("{route}: could not read {table}: {error}"))?;
    let count = row
        .try_get::<i64, _>(0)
        .map_err(|error| format!("{route}: could not decode {table}'s count: {error}"))?;
    if count != 1 {
        return Err(format!(
            "{route}: {table} holds {count} rows for {key} {id} after the write, so the set's \
             object cannot be served"
        ));
    }
    Ok(())
}

/// Read one asset back and require the type and the byte count the set asked
/// for, so a set whose asset cannot be served refuses here and not in a region
/// that logs "asset ID ... could not be found" and starts no script.
async fn require_asset(
    conn: &mut SqliteConnection,
    asset: &str,
    bytes: usize,
    route: &str,
) -> Result<(), String> {
    let row: Option<(i64, i64)> =
        sqlx::query_as::<_, (i64, i64)>("SELECT Type, length(Data) FROM assets WHERE UUID = ?")
            .bind(asset)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| format!("{route}: could not read asset {asset}: {error}"))?;
    let (ty, length) = row.ok_or_else(|| {
        format!(
            "{route}: asset {asset} is not in the store after the write, so the region cannot \
             fetch the script's source"
        )
    })?;
    if ty != ASSET_TYPE_LSL_TEXT {
        return Err(format!(
            "{route}: asset {asset} is stored as type {ty}, and PhloxScriptLoader refuses an \
             asset whose type is not {ASSET_TYPE_LSL_TEXT}"
        ));
    }
    if length as usize != bytes {
        return Err(format!(
            "{route}: asset {asset} is stored with {length} bytes and the set names {bytes}"
        ));
    }
    Ok(())
}

/// Table and column names are this module's own constants, never the set's, but
/// they reach a format string, so each is checked against the identifiers this
/// harness writes before it is interpolated.
fn check_name(name: &str) -> Result<&'static str, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("{name} is not an identifier"));
    }
    match name {
        "prims" | "primshapes" | "primitems" | "assets" => Ok(match name {
            "prims" => "prims",
            "primshapes" => "primshapes",
            "primitems" => "primitems",
            _ => "assets",
        }),
        "UUID" | "itemID" => Ok(match name {
            "UUID" => "UUID",
            _ => "itemID",
        }),
        _ => Err(format!(
            "{name} is not a table or column this harness writes into a region store"
        )),
    }
}

/// Quote one id for an `IN` clause. Ids reach this from `Uuid::to_string()`, so
/// each is 36 characters of hexadecimal and dashes and carries no quote; the
/// check is here rather than assumed, because the result goes into SQL.
fn quoted(id: &str) -> Result<String, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(format!(
            "{id:?} is not a uuid this harness can quote into SQL"
        ));
    }
    Ok(format!("'{id}'"))
}

/// One SQL literal. Text is quoted with `'` doubled and refuses the control
/// characters [`plain`] already keeps out of a set, which is the last line of
/// defence for a value a later edit could add; a blob is `X'...'`.
fn literal(value: &Value) -> Result<String, String> {
    match value {
        Value::Null => Ok("NULL".to_owned()),
        Value::Int(value) => Ok(value.to_string()),
        Value::Float(value) => Ok(value.to_string()),
        Value::Text(text) => {
            if text.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}') {
                return Err("a stored text value holds a control character".to_owned());
            }
            let mut out = String::with_capacity(text.len() + 3);
            out.push('\'');
            for c in text.chars() {
                if c == '\'' {
                    out.push('\'');
                }
                out.push(c);
            }
            out.push('\'');
            Ok(out)
        }
        Value::Blob(bytes) => {
            let mut out = String::with_capacity(bytes.len() * 2 + 3);
            out.push_str("X'");
            for byte in bytes {
                let _ = write!(out, "{byte:02X}");
            }
            out.push('\'');
            Ok(out)
        }
    }
}

/// One `INSERT OR REPLACE` for one row, from the row's own column list.
fn insert_sql(table: &str, row: &Row) -> Result<String, String> {
    let table = check_name(table)?;
    let columns = row.columns();
    let mut sql = format!("INSERT OR REPLACE INTO {table} (");
    sql.push_str(&columns.join(", "));
    sql.push_str(") VALUES (");
    for (index, (_, value)) in row.0.iter().enumerate() {
        if index > 0 {
            sql.push_str(", ");
        }
        sql.push_str(&literal(value)?);
    }
    sql.push(')');
    Ok(sql)
}

async fn open(db: &Path) -> Result<SqliteConnection, String> {
    SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(db))
        .await
        .map_err(|error| format!("could not open {}: {error}", db.display()))
}

async fn apply(conn: &mut SqliteConnection, sql: &str, route: &str) -> Result<(), String> {
    sqlx::raw_sql(sql)
        .execute(&mut *conn)
        .await
        .map_err(|error| format!("{route}: {error}"))?;
    Ok(())
}

async fn close(conn: SqliteConnection, db: &Path) -> Result<(), String> {
    conn.close()
        .await
        .map_err(|error| format!("could not close {}: {error}", db.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A set built here rather than read, so the write path is exercised
    /// against values the committed fixtures do not carry.
    fn sample() -> Set {
        Set {
            objects: vec![Object {
                id: Uuid::parse_str("89500003-0000-4000-8000-000000000001").unwrap(),
                name: "sample scripted object".to_owned(),
                position: [128.0, 128.0, 26.0],
                size: [2.0, 3.0, 0.5],
                owner: Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap(),
                physics: true,
                temporary: false,
                scripts: vec![Script {
                    name: "sample".to_owned(),
                    item: Uuid::parse_str("89500003-0000-4000-8000-000000000101").unwrap(),
                    asset: Uuid::parse_str("89500003-0000-4000-8000-000000000201").unwrap(),
                    witness: "ferroan scripted sample started".to_owned(),
                    source: b"default {\n    state_entry() { llSay(0, \"x\"); }\n}".to_vec(),
                }],
            }],
        }
    }

    /// A folder under the system temporary directory, named for the test, and
    /// removed again by the test that made it.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ferroan-q895-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// One set folder under `dir`: `set.json`, plus the one source file `ONE`
    /// names. Returned is the folder, which is what `load_dir` takes.
    fn put(dir: &Path, name: &str, json: &str) -> PathBuf {
        let folder = dir.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("set.json"), json).unwrap();
        fs::write(folder.join("probe.lsl"), b"default {\n}\n").unwrap();
        folder
    }

    /// `ONE` with one field changed. Every refusal below drives the real loader
    /// through `load_dir`, so none of them re-parses its own JSON and proves
    /// nothing about the refusals.
    fn edit(change: impl FnOnce(&mut serde_json::Value)) -> String {
        let mut value: serde_json::Value = serde_json::from_str(ONE).unwrap();
        change(&mut value);
        value.to_string()
    }

    /// `ONE` with `OBJECTS + 8` objects instead of one, each with its own ids
    /// and its own witness line, so the only thing out of bounds is the count.
    fn many_objects() -> String {
        let mut root: serde_json::Value = serde_json::from_str(ONE).unwrap();
        let base = root["objects"][0].clone();
        let mut objects = Vec::new();
        for index in 0..(OBJECTS + 8) {
            let mut object = base.clone();
            let suffix = format!("{index:012}");
            object["id"] = serde_json::Value::String(format!("89500004-0000-4000-8000-{suffix}"));
            let mut script = object["scripts"][0].clone();
            script["item"] = serde_json::Value::String(format!("89500004-0001-4000-8000-{suffix}"));
            script["asset"] =
                serde_json::Value::String(format!("89500004-0002-4000-8000-{suffix}"));
            script["witness"] =
                serde_json::Value::String(format!("ferroan scripted probe {index} started"));
            object["scripts"] = serde_json::Value::Array(vec![script]);
            objects.push(object);
        }
        root["objects"] = serde_json::Value::Array(objects);
        root.to_string()
    }

    /// `ONE` with `SCRIPTS + 1` scripts on its one object, each with its own ids
    /// and witness line, so the only thing out of bounds is the count.
    fn many_scripts() -> String {
        let mut root: serde_json::Value = serde_json::from_str(ONE).unwrap();
        let base = root["objects"][0]["scripts"][0].clone();
        let mut scripts = Vec::new();
        for index in 0..(SCRIPTS + 1) {
            let mut script = base.clone();
            let suffix = format!("{index:012}");
            script["item"] = serde_json::Value::String(format!("89500004-0001-4000-8000-{suffix}"));
            script["asset"] =
                serde_json::Value::String(format!("89500004-0002-4000-8000-{suffix}"));
            script["witness"] =
                serde_json::Value::String(format!("ferroan scripted probe {index} started"));
            scripts.push(script);
        }
        root["objects"][0]["scripts"] = serde_json::Value::Array(scripts);
        root.to_string()
    }

    /// One table's row count, as an integer.
    fn count(db: &Path, table: &str) -> i64 {
        let rows = with_rows(db, &format!("SELECT COUNT(*) FROM {table}"), "");
        assert_eq!(rows.len(), 1);
        rows[0].try_get::<i64, _>(0).unwrap()
    }

    /// One object, one script, one source file. Every refusal test below starts
    /// from it and changes one field.
    const ONE: &str = r#"{
  "objects": [
    {
      "id": "89500004-0000-4000-8000-000000000001",
      "name": "refusal probe",
      "position": [128.0, 128.0, 26.0],
      "size": [1.0, 1.0, 1.0],
      "owner": "estate",
      "physics": false,
      "temporary": false,
      "scripts": [
        {
          "name": "probe",
          "source": "probe.lsl",
          "item": "89500004-0000-4000-8000-000000000101",
          "asset": "89500004-0000-4000-8000-000000000201",
          "witness": "ferroan scripted probe started"
        }
      ]
    }
  ]
}"#;

    #[test]
    fn the_committed_sets_load_and_their_scripts_agree_with_them() {
        let names = ["trivial", "collision-plate", "corners", "local-teleport"];
        for name in names {
            let set = load(name).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(!set.objects.is_empty());
            let mut lines = BTreeSet::new();
            for object in &set.objects {
                for script in &object.scripts {
                    assert!(lines.insert(script.witness.as_str()));
                    // The loader refuses this, and the check is here too because
                    // the two assertions below cannot see it: a source that
                    // contains the ask contains its own witness line whatever
                    // that line is, so a set whose witness *was* the ask would
                    // pass both of them and the bot would then count its own
                    // outbound question as an answer.
                    assert_ne!(
                        script.witness,
                        ferroan_bot::scripted_objects::ASK,
                        "{name}/{}: the witness line is the ask itself, so the bot would \
                         report a set whose scripts never started",
                        script.name
                    );
                    let text = String::from_utf8_lossy(&script.source);
                    assert!(
                        text.contains(&script.witness),
                        "{name}/{}: {} does not say the witness line its set.json names",
                        script.name,
                        script.witness
                    );
                    assert!(
                        text.contains(ferroan_bot::scripted_objects::ASK),
                        "{name}/{}: {} does not listen for the ask, so a bot that logs in \
                         after the region started cannot hear the witness",
                        script.name,
                        script.witness
                    );
                    // A hand-written source ends with a newline, which 658 of
                    // the 677 `.lsl` files this tree tracks do; the 19 that do
                    // not are the `fixtures/script-oracle/` inputs, which are
                    // byte-exact captured source and are not touched here. Both
                    // figures are a census and not a recall — `git ls-files
                    // '*.lsl'` for the list, the last byte of each file for the
                    // rest, counted 2026-12-29 when `corners/` joined the tree —
                    // and the sentence it replaces read 622 of 640 with 18
                    // without, which no run had ever re-measured. The
                    // check is a truncation guard as much as a convention: a
                    // source cut off mid-file still compiles to something and
                    // still says nothing, so the byte that says a file was
                    // written whole is worth asserting before a server starts.
                    assert!(
                        script.source.ends_with(b"\n"),
                        "{name}/{}: {} does not end with a newline",
                        script.name,
                        script.witness
                    );
                }
            }
            // One pair per script, each carrying the uuid of the object its
            // script belongs to, so the waiter can match a heard line against
            // the object that owes it and not against any sender, and each
            // carrying that object's position, so a waiter that has to walk to
            // an out-of-range object walks to where the set put it.
            let witnesses = set.witnesses();
            assert_eq!(witnesses.len(), lines.len());
            for expected in &witnesses {
                let owner = set
                    .objects
                    .iter()
                    .find(|object| object.id == expected.object)
                    .unwrap_or_else(|| panic!("{name}: no object carries the uuid the pair names"));
                assert!(lines.contains(expected.line.as_str()));
                assert_eq!(
                    expected.position, owner.position,
                    "{name}: the pair's position is not the object's own"
                );
            }
            // The four corners are the review's set and no other, and this is
            // the test that reads them off the committed fixture. `tools/bot`
            // holds the same four ids, positions and lines in a public `CORNERS`
            // const because the bot crate carries no JSON dependency to read the
            // fixture with, so without this the fixture could be edited and both
            // would stay green while the bot's claim about "the committed set"
            // was about a set the tree does not carry. The bot's own doc names
            // this test, and the const's four triples are read below: naming the
            // test is not the tie, comparing against it is.
            if name == "corners" {
                // Ordered on both sides and not a set, because the order is one
                // of the two claims these four triples carry. `CORNERS`'s own
                // doc says it holds them "in the order
                // `fixtures/scripted-objects/corners/set.json` names them",
                // `corner_witnesses` says that order is the order `visit` walks
                // them in, and `corner(n)` and `corner_line(n)` read the set's
                // nth corner out of the const by index. A `BTreeSet` on either
                // half holds the four triples and not their order, so reversing
                // the fixture's `objects` array would leave all three claims
                // describing a set this tree no longer commits with every
                // assertion in the tree green. `Set::witnesses` walks `objects`
                // in the order the JSON array names them, so this `Vec` is the
                // fixture's order and the const's below has to be the same one.
                let actual: Vec<(String, String, String)> = witnesses
                    .iter()
                    .map(|pair| {
                        (
                            pair.object.to_string(),
                            format!(
                                "{}/{}/{}",
                                pair.position[0], pair.position[1], pair.position[2],
                            ),
                            pair.line.clone(),
                        )
                    })
                    .collect();
                let wanted: Vec<(String, String, String)> = [
                    (
                        "89500003-0000-4000-8000-000000000001",
                        "24/24/26.5",
                        "ferroan scripted corner 1 started",
                    ),
                    (
                        "89500003-0000-4000-8000-000000000002",
                        "24/224/26.5",
                        "ferroan scripted corner 2 started",
                    ),
                    (
                        "89500003-0000-4000-8000-000000000003",
                        "224/24/26.5",
                        "ferroan scripted corner 3 started",
                    ),
                    (
                        "89500003-0000-4000-8000-000000000004",
                        "224/224/26.5",
                        "ferroan scripted corner 4 started",
                    ),
                ]
                .into_iter()
                .map(|(id, position, line)| {
                    (id.to_string(), position.to_string(), line.to_string())
                })
                .collect();
                assert_eq!(
                    actual, wanted,
                    "corners/set.json is not the four corners in the order the bot's \
                     witness tests are written against, so those tests would be \
                     holding a set, or a walk order, this tree does not commit"
                );
                // The bot's half of the tie, read and not recalled: the corners
                // tests in `tools/bot` walk the bot crate's public `CORNERS`
                // const, so an edit to that const has to fail here too, or the
                // module would hold a set this tree does not commit with every
                // test in it green. Both halves are held against the literals
                // above, which is the anchor neither of them moves with, and
                // both are held in order, so the const's own claim about the
                // fixture's order is a claim something reads rather than one a
                // doc comment makes about itself.
                let bot: Vec<(String, String, String)> = ferroan_bot::scripted_objects::CORNERS
                    .iter()
                    .map(|corner| {
                        (
                            corner.id.to_string(),
                            format!(
                                "{}/{}/{}",
                                corner.position[0], corner.position[1], corner.position[2],
                            ),
                            corner.line.to_string(),
                        )
                    })
                    .collect();
                assert_eq!(
                    bot, wanted,
                    "the bot crate's CORNERS const is not the four corners in the \
                     order fixtures/scripted-objects/corners/set.json commits them, \
                     so the corners tests in tools/bot are written against a set, \
                     or a walk order, this tree does not carry"
                );
            }
        }
        // The list is a claim about which sets the tree commits, and nothing
        // held it against the folder until now. Deleting or renaming a set is
        // already loud, because `load` answers an error and the panic above
        // names it; what was silent was the list. A set dropped from it stops
        // being loaded and this test stays green over a tree whose committed
        // sets and whose loaded sets are no longer the same, which is how the
        // corners tie inside the loop could be skipped without reddening: it
        // runs only while the loop happens to meet `corners`. The folder is
        // the anchor and the list the claim, so the two are asserted equal and
        // a set can neither join the tree untested nor leave it unremarked.
        let committed: BTreeSet<String> = std::fs::read_dir(crate::repo_root().join(FOLDER))
            .unwrap_or_else(|error| {
                panic!(
                    "{}: cannot be read: {error}",
                    crate::repo_root().join(FOLDER).display()
                )
            })
            .filter_map(|entry| {
                let entry =
                    entry.unwrap_or_else(|error| panic!("{FOLDER}: cannot be read: {error}"));
                if !entry.path().is_dir() {
                    return None;
                }
                Some(
                    entry
                        .file_name()
                        .into_string()
                        .unwrap_or_else(|name| panic!("{FOLDER}: {name:?} is not UTF-8")),
                )
            })
            .collect();
        let loaded: BTreeSet<String> = names.into_iter().map(String::from).collect();
        assert_eq!(
            committed, loaded,
            "the sets this test loads are not the sets {FOLDER} commits, so a \
             set the tree carries is never loaded and never checked, and the \
             corners tie inside the loop runs or does not with nothing saying so"
        );
    }

    #[test]
    fn every_column_the_rows_carry_is_a_column_both_committed_stores_have() {
        let set = sample();
        let object = &set.objects[0];
        let rows = [
            ("prims", prim_row(object, &Uuid::nil()), 105usize),
            ("primshapes", shape_row(object), 30),
            ("primitems", item_row(object, &object.scripts[0]), 20),
        ];
        for (table, row, expected) in rows {
            assert_eq!(
                row.columns().len(),
                expected,
                "{table} lost or gained a column"
            );
            for fixture in STORE_FIXTURES {
                let stored = pragma(&crate::repo_root().join(fixture), table);
                let written: Vec<String> = row.columns().into_iter().map(str::to_owned).collect();
                assert_eq!(
                    written, stored,
                    "{fixture}'s {table} columns are not the ones the row writes, in order"
                );
            }
        }
        let asset = asset_row(&object.scripts[0], &object.owner);
        let stored = pragma(&crate::repo_root().join(ASSET_STORE_FIXTURE), "assets");
        let written: Vec<String> = asset.columns().into_iter().map(str::to_owned).collect();
        assert_eq!(written, stored);
    }

    #[test]
    fn the_texture_entry_is_the_bytes_the_committed_prim_store_carries() {
        let db = crate::repo_root().join(SHAPE_SOURCE.0);
        let dir = scratch("texture");
        let copy = dir.join("scene.db");
        fs::copy(&db, &copy).unwrap();
        let stored: Vec<String> = with_query(
            &copy,
            "SELECT hex(Texture) FROM primshapes WHERE UUID = ?",
            SHAPE_SOURCE.1,
        );
        assert_eq!(
            stored.len(),
            1,
            "{} carries no shape row for its box root",
            db.display()
        );
        let mut expected = String::new();
        for byte in TEXTURE_ENTRY {
            let _ = write!(expected, "{byte:02X}");
        }
        assert_eq!(
            stored[0],
            expected,
            "TEXTURE_ENTRY has drifted from {}",
            db.display()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_set_is_read_and_its_fields_parsed() {
        let dir = put(&scratch("loads"), "loads", ONE);
        let set = load_dir(&dir, "loads").unwrap();
        assert_eq!(set.objects.len(), 1);
        let object = &set.objects[0];
        assert_eq!(object.name, "refusal probe");
        assert_eq!(object.position, [128.0, 128.0, 26.0]);
        assert_eq!(object.size, [1.0, 1.0, 1.0]);
        assert_eq!(
            object.owner.to_string(),
            crate::live::ESTATE_OWNER,
            "\"estate\" resolves to the harness's estate account"
        );
        assert!(!object.physics && !object.temporary);
        assert_eq!(object.scripts[0].source, b"default {\n}\n");
        let witnesses = set.witnesses();
        assert_eq!(witnesses.len(), 1, "one script, one pair");
        assert_eq!(witnesses[0].object, object.id);
        assert_eq!(witnesses[0].line, "ferroan scripted probe started");
        assert_eq!(
            witnesses[0].position, object.position,
            "the pair carries the position the waiter walks to"
        );
        let _ = fs::remove_dir_all(&dir);

        // Both named accounts, and an owner given as a uuid.
        let cases = [
            (
                "chat",
                ONE.replace("\"owner\": \"estate\"", "\"owner\": \"chat\""),
                crate::live::CHAT_USER,
            ),
            (
                "by-uuid",
                ONE.replace(
                    "\"owner\": \"estate\"",
                    &format!("\"owner\": \"{}\"", crate::live::CHAT_USER),
                ),
                crate::live::CHAT_USER,
            ),
        ];
        for (name, json, expected) in cases {
            let dir = put(&scratch(name), name, &json);
            let set = load_dir(&dir, name).unwrap();
            assert_eq!(set.objects[0].owner.to_string(), expected, "{name}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_set_past_a_size_bound_is_refused_by_name() {
        let dir = scratch("bounds");

        // The set file itself, past `live.scripted-set-bytes`. Trailing
        // whitespace is legal JSON, so the only thing past the bound is size.
        let oversized = format!("{ONE}{}", " ".repeat((SET_BYTES + 1024) as usize));
        let folder = put(&dir, "oversized", &oversized);
        let error = load_dir(&folder, "oversized").unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_SCRIPTED_SET_BYTES),
            "{error}"
        );

        // Too many objects, past `live.scripted-objects`.
        let folder = put(&dir, "many-objects", &many_objects());
        let error = load_dir(&folder, "many-objects").unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_SCRIPTED_OBJECTS),
            "{error}"
        );

        // Too many scripts on one object, past `live.scripted-scripts`.
        let folder = put(&dir, "many-scripts", &many_scripts());
        let error = load_dir(&folder, "many-scripts").unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_SCRIPTED_SCRIPTS),
            "{error}"
        );

        // One source file past `live.scripted-source-bytes`.
        let folder = dir.join("huge-source");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("set.json"), ONE).unwrap();
        fs::write(
            folder.join("probe.lsl"),
            vec![b'x'; SOURCE_BYTES as usize + 1],
        )
        .unwrap();
        let error = load_dir(&folder, "huge-source").unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_SCRIPTED_SOURCE_BYTES),
            "{error}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_set_with_a_bad_field_is_refused_and_says_which() {
        let dir = scratch("fields");
        let cases: Vec<(&str, String, &str)> = vec![
            (
                "uuid",
                edit(|value| {
                    value["objects"][0]["id"] = serde_json::Value::String("not-a-uuid".to_owned());
                }),
                "is not a uuid",
            ),
            (
                "dup-item",
                edit(|value| {
                    let first = value["objects"][0]["scripts"][0].clone();
                    let mut second = value["objects"][0]["scripts"][0].clone();
                    second["name"] = serde_json::Value::String("probe-two".to_owned());
                    second["asset"] = serde_json::Value::String(
                        "89500004-0000-4000-8000-000000000202".to_owned(),
                    );
                    value["objects"][0]["scripts"] = serde_json::Value::Array(vec![first, second]);
                }),
                "item id",
            ),
            (
                "dup-asset",
                edit(|value| {
                    let first = value["objects"][0]["scripts"][0].clone();
                    let mut second = value["objects"][0]["scripts"][0].clone();
                    second["name"] = serde_json::Value::String("probe-two".to_owned());
                    second["item"] = serde_json::Value::String(
                        "89500004-0000-4000-8000-000000000102".to_owned(),
                    );
                    value["objects"][0]["scripts"] = serde_json::Value::Array(vec![first, second]);
                }),
                "asset id",
            ),
            (
                "dup-witness",
                edit(|value| {
                    let first = value["objects"][0]["scripts"][0].clone();
                    let mut second = value["objects"][0]["scripts"][0].clone();
                    second["name"] = serde_json::Value::String("probe-two".to_owned());
                    second["item"] = serde_json::Value::String(
                        "89500004-0000-4000-8000-000000000102".to_owned(),
                    );
                    second["asset"] = serde_json::Value::String(
                        "89500004-0000-4000-8000-000000000202".to_owned(),
                    );
                    value["objects"][0]["scripts"] = serde_json::Value::Array(vec![first, second]);
                }),
                "two scripts",
            ),
            (
                "witness-is-the-ask",
                edit(|value| {
                    value["objects"][0]["scripts"][0]["witness"] =
                        serde_json::Value::String(ferroan_bot::scripted_objects::ASK.to_owned());
                }),
                "the ask itself",
            ),
            (
                "empty-name",
                edit(|value| {
                    value["objects"][0]["name"] = serde_json::Value::String(String::new());
                }),
                "name is empty",
            ),
            (
                "control",
                edit(|value| {
                    value["objects"][0]["name"] =
                        serde_json::Value::String("bad\u{1}name".to_owned());
                }),
                "control character",
            ),
            (
                "long-name",
                edit(|value| {
                    value["objects"][0]["name"] =
                        serde_json::Value::String("n".repeat(NAME_BYTES as usize + 1));
                }),
                ferroan_diag::LIVE_SCRIPTED_NAME_BYTES,
            ),
            (
                "zero-size",
                edit(|value| {
                    value["objects"][0]["size"] = serde_json::Value::Array(vec![
                        serde_json::Value::from(0.0),
                        serde_json::Value::from(1.0),
                        serde_json::Value::from(1.0),
                    ]);
                }),
                "greater than zero",
            ),
            (
                "unknown-field",
                edit(|value| {
                    value["objects"][0]["physiks"] = serde_json::Value::Bool(false);
                }),
                "unknown field",
            ),
            (
                "no-scripts",
                edit(|value| {
                    value["objects"][0]["scripts"] = serde_json::Value::Array(vec![]);
                }),
                "witnesses nothing",
            ),
        ];
        for (name, json, expected) in cases {
            let folder = put(&dir, name, &json);
            let error = load_dir(&folder, name).unwrap_err();
            assert!(
                error.contains(expected),
                "{name}: the refusal says {error:?}, which does not carry {expected:?}"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_position_or_size_that_is_not_finite_is_refused() {
        // JSON cannot carry a NaN, so this is checked at the function rather
        // than through a set file: a `1e999` token would have to reach
        // serde_json as an infinity first, and the refusal must not depend on
        // how that parser rounds.
        assert!(finite("the set", "position", &[f32::NAN, 0.0, 0.0]).is_err());
        assert!(finite("the set", "position", &[f32::INFINITY, 0.0, 0.0]).is_err());
        assert!(finite("the set", "size", &[0.0, f32::NEG_INFINITY, 0.0]).is_err());
        assert!(finite("the set", "position", &[1.0, 2.0, 3.0]).is_ok());
    }

    #[test]
    fn a_source_path_cannot_leave_the_set_folder() {
        for (name, expected) in [
            ("../elsewhere.lsl", "not a file name"),
            ("a/b.lsl", "not a file name"),
            ("probe.txt", "not a .lsl file"),
        ] {
            let error = source_file(Path::new("/nowhere"), "the set", name).unwrap_err();
            assert!(error.contains(expected), "{name}: {error}");
        }
    }

    /// The three refusals above all fire before the join, because a name that
    /// carries a separator never reaches it, and a name that does not always
    /// satisfies a lexical `starts_with`. A link inside the set's folder is the
    /// one case the resolved-path check exists for, and so the only one that can
    /// reach it.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_source_that_links_out_of_the_set_folder_is_refused() {
        let dir = scratch("source-link");
        let folder = dir.join("linked");
        fs::create_dir_all(&folder).unwrap();
        let outside = scratch("source-link-outside");
        fs::write(outside.join("probe.lsl"), b"default {\n}\n").unwrap();
        std::os::unix::fs::symlink(outside.join("probe.lsl"), folder.join("probe.lsl")).unwrap();

        let error = source_file(&folder, "the set", "probe.lsl").unwrap_err();
        assert!(
            error.contains("leaves the set's folder"),
            "the link was read instead of refused, and the refusal says {error:?}"
        );
        // The same folder holding a source that is really there is not refused,
        // so the check bounds where a source may come from and not that it must
        // be absent.
        fs::remove_file(folder.join("probe.lsl")).unwrap();
        fs::write(folder.join("probe.lsl"), b"default {\n}\n").unwrap();
        assert!(
            source_file(&folder, "the set", "probe.lsl").is_ok(),
            "a source inside the folder was refused"
        );

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn the_region_store_round_trips_a_set_and_refuses_a_second_installation() {
        let dir = scratch("round-trip");
        let db = dir.join("OpenSim.db");
        fs::copy(
            crate::repo_root().join("fixtures/regionstore/objects.db"),
            &db,
        )
        .unwrap();
        let region = Uuid::parse_str(crate::live::REGION_UUID).unwrap();
        let set = sample();
        install_region_store(&db, &set, &region).unwrap();

        let id = set.objects[0].id.to_string();
        let rows = with_rows(
            &db,
            "SELECT ObjectFlags, Name, GroupPositionX, GroupPositionY, GroupPositionZ, \
             PhysicsShapeType, LinkNumber, UUID, RezzerID, Text FROM prims WHERE UUID = ?",
            &id,
        );
        assert_eq!(
            rows.len(),
            1,
            "the prim is not in the store after the write"
        );
        let row = &rows[0];
        assert_eq!(
            row.try_get::<String, _>(1).unwrap(),
            "sample scripted object"
        );
        assert_eq!(row.try_get::<f64, _>(2).unwrap(), 128.0);
        assert_eq!(row.try_get::<f64, _>(3).unwrap(), 128.0);
        assert_eq!(row.try_get::<f64, _>(4).unwrap(), 26.0);
        // The literal, not [`PHYS_SHAPE_PRIM`]: a constant that moved would move
        // this with it and prove nothing. 0 is `PhysShapeType.prim`
        // (`ExtraPhysicsData.cs` 32 at Pin10) and 1 is `none` (33), the one value
        // C# repairs away on a root while loading
        // (`SceneObjectPart.cs` 1943-1944) and Ferroan reads as stored.
        assert_eq!(
            row.try_get::<i64, _>(5).unwrap(),
            0,
            "a box root stores PhysShapeType.prim (0), not none (1)"
        );
        assert_eq!(row.try_get::<i64, _>(6).unwrap(), 1);
        assert_eq!(row.try_get::<String, _>(7).unwrap(), id);
        // `Physics` is set and `Scripted` is not: the region adds that bit when
        // it starts the script, so a stored one would be a claim the load
        // removes. The literal, not [`FLAG_PHYSICS`]: a constant that moved to
        // the wrong row would move this assertion with it and prove nothing,
        // and `prim_row` sets the column from that same constant, so the two
        // would agree whatever it held. `0x1` is `PrimFlags.Physics`, the bit
        // the pin casts `ObjectFlags` to at `SQLiteSimulationData.cs` 1757 and
        // Ferroan decodes at `crates/ferroan-scene/src/xml.rs` 1127, and
        // `Scripted` is 0x40 (1133), which is why equality with 1 says it too.
        assert_eq!(
            row.try_get::<i64, _>(0).unwrap(),
            0x1,
            "a scripted object stores PrimFlags.Physics (0x1) and nothing else, \
             so Scripted (0x40) is not stored"
        );
        // `RezzerID` is one of the columns `buildPrim` reads behind a NULL test,
        // so it is stored NULL and the pin takes its documented branch rather
        // than a value this harness would have to invent.
        assert!(row.try_get::<Option<String>, _>(8).unwrap().is_none());
        assert_eq!(row.try_get::<String, _>(9).unwrap(), "");

        let rows = with_rows(
            &db,
            "SELECT ScaleX, ScaleY, ScaleZ, length(Texture), length(ExtraParams) \
             FROM primshapes WHERE UUID = ?",
            &id,
        );
        assert_eq!(
            rows.len(),
            1,
            "the shape is not in the store after the write"
        );
        assert_eq!(rows[0].try_get::<f64, _>(0).unwrap(), 2.0);
        assert_eq!(rows[0].try_get::<f64, _>(1).unwrap(), 3.0);
        assert_eq!(rows[0].try_get::<f64, _>(2).unwrap(), 0.5);
        assert_eq!(
            rows[0].try_get::<i64, _>(3).unwrap(),
            64,
            "the texture entry is 64 bytes, which buildShape casts as (byte[])"
        );
        assert_eq!(rows[0].try_get::<i64, _>(4).unwrap(), 1);

        let item = set.objects[0].scripts[0].item.to_string();
        let rows = with_rows(
            &db,
            "SELECT invType, assetType, name, assetID, primID FROM primitems WHERE itemID = ?",
            &item,
        );
        assert_eq!(rows.len(), 1, "the script item is not in the store");
        assert_eq!(rows[0].try_get::<i64, _>(0).unwrap(), INVENTORY_TYPE_LSL);
        assert_eq!(rows[0].try_get::<i64, _>(1).unwrap(), ASSET_TYPE_LSL_TEXT);
        assert_eq!(rows[0].try_get::<String, _>(2).unwrap(), "sample");
        assert_eq!(
            rows[0].try_get::<String, _>(3).unwrap(),
            set.objects[0].scripts[0].asset.to_string()
        );
        assert_eq!(rows[0].try_get::<String, _>(4).unwrap(), id);

        // A second installation of the same set is refused, not applied twice.
        let error = install_region_store(&db, &set, &region)
            .expect_err("the second installation must refuse");
        assert!(error.contains("already holds"), "{error}");

        // A set naming an id the store already carries is refused before it
        // writes anything, so the committed fixture's own parts survive.
        // `aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa1` is that fixture's "showcase"
        // prim, and the rows are written `INSERT OR REPLACE`, so without the
        // refusal this would quietly take it over.
        let before = count(&db, "prims");
        let clash = Set {
            objects: vec![Object {
                id: Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa1").unwrap(),
                name: "a clash".to_owned(),
                position: [128.0, 128.0, 26.0],
                size: [1.0, 1.0, 1.0],
                owner: set.objects[0].owner,
                physics: false,
                temporary: false,
                scripts: vec![],
            }],
        };
        let error = install_region_store(&db, &clash, &region)
            .expect_err("a clash with a row the store already holds must refuse");
        assert!(
            error.contains("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa1"),
            "{error}"
        );
        assert_eq!(
            count(&db, "prims"),
            before,
            "a refused installation writes nothing"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// A set asking for a temporary object stores the bit every reader of the
    /// pin calls temporary, and not the bit one row further down that no reader
    /// of a loaded object calls it.
    #[test]
    fn a_temporary_object_stores_the_expiry_bit_and_not_the_temporary_bit() {
        let dir = scratch("temporary-flags");
        let db = dir.join("OpenSim.db");
        fs::copy(
            crate::repo_root().join("fixtures/regionstore/objects.db"),
            &db,
        )
        .unwrap();
        let region = Uuid::parse_str(crate::live::REGION_UUID).unwrap();
        let mut set = sample();
        set.objects[0].physics = false;
        set.objects[0].temporary = true;
        install_region_store(&db, &set, &region).unwrap();

        let rows = with_rows(
            &db,
            "SELECT ObjectFlags, PhysicsShapeType FROM prims WHERE UUID = ?",
            &set.objects[0].id.to_string(),
        );
        assert_eq!(rows.len(), 1, "the prim is not in the store");
        // The literals, not [`FLAG_TEMPORARY_ON_REZ`]: a constant that moved to
        // the wrong row would move this assertion with it and prove nothing.
        // 0x20000000 is `PrimFlags.TemporaryOnRez`
        // (`crates/ferroan-scene/src/xml.rs` 1156), the bit
        // `SceneObjectGroup.IsTemporary` 526, `Scene.CleanTempObjects` 6022 and
        // a script's `PRIM_TEMP_ON_REZ` (`LSL_Api.cs` 12153) all read.
        assert_eq!(
            rows[0].try_get::<i64, _>(0).unwrap(),
            0x2000_0000,
            "a temporary object stores PrimFlags.TemporaryOnRez"
        );
        assert_eq!(
            rows[0].try_get::<i64, _>(0).unwrap() & 0x4000_0000,
            0,
            "PrimFlags.Temporary (0x40000000) is not the expiry bit, and a set \
             asking for `temporary` must not store it: nothing that reads a \
             loaded object treats it as temporary"
        );
        // `physics: false` stores no `Physics` bit, so the flags are the expiry
        // bit alone and the assertion above is not a sum of two bits.
        assert_eq!(
            rows[0].try_get::<i64, _>(1).unwrap(),
            0,
            "the shape is unaffected by the flags"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_asset_store_round_trips_a_source_and_refuses_a_missing_store() {
        let dir = scratch("assets");
        let db = dir.join("robust.db.assets");
        let set = sample();
        let script = &set.objects[0].scripts[0];
        let asset = script.asset.to_string();
        install_assets(
            &AssetStore::Robust {
                path: db.clone(),
                create_from: crate::repo_root().join(ASSET_STORE_FIXTURE),
            },
            &set,
        )
        .unwrap();

        let rows = with_rows(
            &db,
            "SELECT Type, length(Data), name, CreatorID FROM assets WHERE UUID = ?",
            &asset,
        );
        assert_eq!(
            rows.len(),
            1,
            "the asset is not in the store after the write"
        );
        assert_eq!(rows[0].try_get::<i64, _>(0).unwrap(), ASSET_TYPE_LSL_TEXT);
        assert_eq!(
            rows[0].try_get::<i64, _>(1).unwrap() as usize,
            script.source.len()
        );
        assert_eq!(rows[0].try_get::<String, _>(2).unwrap(), "sample");
        assert_eq!(
            rows[0].try_get::<String, _>(3).unwrap(),
            set.objects[0].owner.to_string()
        );
        // The bytes are the source verbatim: `Utils.BytesToString(asset.Data)`
        // decodes them as text at `SceneObjectPartInventory.cs` 553.
        let bytes = with_query(
            &db,
            "SELECT CAST(Data AS TEXT) FROM assets WHERE UUID = ?",
            &asset,
        );
        assert_eq!(bytes[0].as_bytes(), &script.source[..]);

        // A store that does not exist and has no fixture to be created from is
        // refused by name.
        let error = install_assets(
            &AssetStore::Robust {
                path: dir.join("absent.db.assets"),
                create_from: dir.join("absent-fixture.db"),
            },
            &set,
        )
        .expect_err("a store that cannot be created must refuse");
        assert!(error.contains("absent-fixture.db"), "{error}");

        // The Rust arm's store is the one the run copied, and it is written in
        // place rather than created.
        let rust = dir.join("assets.db");
        fs::copy(crate::repo_root().join(ASSET_STORE_FIXTURE), &rust).unwrap();
        install_assets(&AssetStore::Rust(rust.clone()), &set).unwrap();
        let rows = with_rows(
            &rust,
            "SELECT Type, length(Data) FROM assets WHERE UUID = ?",
            &asset,
        );
        assert_eq!(rows[0].try_get::<i64, _>(0).unwrap(), ASSET_TYPE_LSL_TEXT);
        assert_eq!(
            rows[0].try_get::<i64, _>(1).unwrap(),
            script.source.len() as i64
        );

        // A file that is not a database at all is refused by name rather than
        // reported as a set that loaded.
        let bogus = dir.join("not-a-store.db");
        fs::write(&bogus, b"this is not a SQLite file").unwrap();
        let error = install_assets(&AssetStore::Rust(bogus.clone()), &set)
            .expect_err("a store that is not a database must refuse");
        assert!(error.contains("not-a-store.db"), "{error}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_asset_store_refuses_an_asset_id_the_served_store_already_carries() {
        let dir = scratch("asset-clash");
        let db = dir.join("assets.db");
        fs::copy(crate::repo_root().join(ASSET_STORE_FIXTURE), &db).unwrap();
        let set = sample();
        let script = &set.objects[0].scripts[0];
        let asset = script.asset.to_string();

        // The store a run serves is not empty: the `--rust assets` arm copies
        // the seeded library (`xtask/src/assets.rs` 279-289), which carries the
        // texture its loader stored. One of those rows, under the id this set
        // names, with a name and bytes of its own.
        let library = b"default {\n    state_entry() { llOwnerSay(\"library\"); }\n}\n";
        let mut row = Row::default();
        row.text("UUID", &asset);
        row.text("Name", "a source the served store carries");
        row.text("Description", "");
        // `Type` is the one field a replace would leave looking right, which is
        // why the witness below is the name and the length and not the type.
        row.int("Type", ASSET_TYPE_LSL_TEXT);
        row.int("Local", 0);
        row.int("Temporary", 0);
        row.int("asset_flags", 0);
        row.text("CreatorID", &set.objects[0].owner.to_string());
        row.blob("Data", library);
        execute(&db, &insert_sql("assets", &row).unwrap());

        let error = install_assets(&AssetStore::Rust(db.clone()), &set)
            .expect_err("an id the served store already holds must refuse");
        assert!(error.contains(&asset), "{error}");
        assert!(error.contains("assets.db"), "{error}");

        // The refusal wrote nothing. `INSERT OR REPLACE` would have left the
        // set's own source in the row, and `require_asset` reads the type and
        // the length of exactly that row, so it would then have passed and the
        // run would have started a region over an asset it had overwritten.
        assert_ne!(library.len(), script.source.len());
        let rows = with_rows(
            &db,
            "SELECT Name, length(Data), CAST(Data AS TEXT) FROM assets WHERE UUID = ?",
            &asset,
        );
        assert_eq!(rows.len(), 1, "the store lost the row it already held");
        assert_eq!(
            rows[0].try_get::<String, _>(0).unwrap(),
            "a source the served store carries"
        );
        assert_eq!(
            rows[0].try_get::<i64, _>(1).unwrap(),
            library.len() as i64,
            "the refused install replaced the served asset"
        );
        assert_eq!(
            rows[0].try_get::<String, _>(2).unwrap().as_bytes(),
            &library[..]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sql_literal_carrying_a_quote_or_a_control_character() {
        let mut row = Row::default();
        row.text("Name", "it's a 'quoted' name");
        let sql = insert_sql("prims", &row).unwrap();
        assert!(sql.contains("'it''s a ''quoted'' name'"), "{sql}");

        let mut row = Row::default();
        row.text("Name", "bad\u{7}name");
        assert!(insert_sql("prims", &row).is_err());

        let mut row = Row::default();
        row.blob("Data", &[0x00, 0xFF, 0x10]);
        let sql = insert_sql("assets", &row).unwrap();
        assert!(sql.contains("X'00FF10'"), "{sql}");

        assert!(quoted("89500004-0000-4000-8000-000000000001").is_ok());
        assert!(quoted("'; DROP TABLE prims; --").is_err());
        assert!(check_name("prims").is_ok());
        assert!(check_name("prims; DROP TABLE prims").is_err());
        assert!(check_name("").is_err());
    }

    /// One table's column names, in order, from a committed store. The store is
    /// copied first: reading a committed fixture through a connection risks
    /// leaving a `-journal` beside it, and `cargo xtask check` would see it.
    fn pragma(db: &Path, table: &str) -> Vec<String> {
        let dir = scratch(&format!("pragma-{}", table));
        let copy = dir.join("store.db");
        fs::copy(db, &copy).unwrap();
        let names = with_query(
            &copy,
            &format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid"),
            "",
        );
        assert!(!names.is_empty(), "{table} has no columns");
        let _ = fs::remove_dir_all(&dir);
        names
    }

    /// One column of every row, as text, from a store the caller already holds
    /// a copy of. An empty `id` runs the statement unbound.
    fn with_query(db: &Path, sql: &str, id: &str) -> Vec<String> {
        with_rows(db, sql, id)
            .into_iter()
            .map(|row| row.try_get::<String, _>(0).unwrap())
            .collect()
    }

    /// Every row of one statement, from a store the caller already holds a copy
    /// of. The rows outlive the connection, so a test decodes them after the
    /// runtime has gone.
    fn with_rows(db: &Path, sql: &str, id: &str) -> Vec<sqlx::sqlite::SqliteRow> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let mut conn = open(db).await.unwrap();
                let query = sqlx::query(sql);
                let rows = if id.is_empty() {
                    query.fetch_all(&mut conn).await.unwrap()
                } else {
                    query.bind(id).fetch_all(&mut conn).await.unwrap()
                };
                conn.close().await.unwrap();
                rows
            })
    }

    /// One statement, run to completion and committed, on a store the caller
    /// already holds. `with_rows` reads; this writes, so a test can put a row
    /// in before it calls the install whose refusal it is witnessing.
    fn execute(db: &Path, sql: &str) {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let mut conn = open(db).await.unwrap();
                apply(&mut conn, sql, "the test store").await.unwrap();
                conn.close().await.unwrap();
            })
    }
}
