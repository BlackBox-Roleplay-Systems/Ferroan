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
//   Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveReadRequest.cs
//     (the objects/ branch of DearchiveRegion 475-479, the per-scene tail
//     549-577, its catch 570-576, LoadObjects 678-810)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (ResetIDs 3971-3983, IsAttachment 319-331, AttachmentPoint 445-459,
//     GroupRotation 634-638, AbsolutePosition 931-1003)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs (ResetIDs 3242-3249)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (ResetInventoryIDs 165-205)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (AddRestoredSceneObject 293-362, AddSceneObject 444-534)
//   Source/OpenSim.Framework/TaskInventoryItem.cs (ResetIDs 163-170)
//   Source/OpenSim.Region.Framework/Scenes/Serialization/SceneObjectSerializer.cs
//     (FromXml2Format 277-347)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.Types/Vector3.cs (Vector3 * Quaternion, the rotate_vec form)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `objects/` members of an OAR: [`LoadObjects`]'s decisions and the id
//! reset it runs (`ArchiveReadRequest.cs` 678-810 at Pin10
//! `7dbaf74dd6`).
//!
//! [`load_oar_objects`] walks with [`super::load_oar_with`] and keeps every
//! `objects/` member a load reaches, which is `if (!m_noObjects)` at 477-479:
//! with `--no-objects` the walk keeps nothing and the load places nothing. The
//! walk's own bounds are the archive's — `oar.member-bytes`, `oar.object-bytes`
//! on a kept member and `oar.members` on the member count. This module adds two
//! of its own, both counted over the whole load and both refused before any of
//! the archive's objects are parsed: `oar.objects`, the kept `objects/` member
//! count, and `oar.object-xml-bytes`, their total size. Pin8 has neither.
//!
//! A non-merge load runs `DeleteAllSceneObjects` (553-557) once per scene the
//! walk resolved a member to, before that scene's first object.
//! [`ObjectEvent::Clear`] reports it. The pin's exception is an attachment worn
//! by an avatar, and Ferroan has none until P2.13c, so every live group goes.
//! With `--merge` nothing is deleted.
//!
//! Per member, in the pin's order:
//!
//! - `DeserializeGroupFromXml2` (697), which is
//!   `SceneObjectSerializer.FromXml2Format` and answers no group on a
//!   malformed member. The pin then dereferences the null at 700 or 710 and its
//!   `NullReferenceException` reaches `DearchiveRegion`'s catch (570-576): the
//!   load aborts with `[ARCHIVER]: Error loading parcels or objects`, the
//!   objects already placed stay placed, and no later scene is read.
//!   [`ObjectLoad::unreadable`] reports that path. It does not skip the member:
//!   the pin has no per-object skip for an unreadable object, and the four
//!   skips it does have — a merge collision, the bounding cube, the
//!   displacement clip and an id the scene graph already holds — are reported
//!   as [`ObjectLoad::mergeskip`] and [`ObjectLoad::ignored`] and do not end
//!   the load.
//! - The merge collision test (698-708): with `--merge`, an archived object
//!   whose root id the scene already holds counts as `mergeskip` and is either
//!   deleted (`--mergeReplaceObjects`) or skipped.
//! - The placement transform (715-759), which every loaded object takes: the
//!   deserializer never sets `m_isAttachment` (`SceneObjectGroup.cs` 319-331,
//!   written only by the `AttachmentPoint` setter at 455), so the
//!   `!IsAttachment` test is always true and a group read from an archive is
//!   never an attachment to the position rules. Rotation about the incoming
//!   region's centre, then the bounding cube, then the displacement; the last
//!   two can skip the object.
//! - `ResetIDs` (769), which gives every part a new uuid, keeps its link
//!   number, drops its local id, and gives every task-inventory item a new id
//!   parented to its part's new uuid. The reset is what makes a stored-row
//!   compare fold ids instead of ignoring their rows.
//! - The telehub fix-up (764-777): an object whose archived root id is the
//!   live telehub takes the live id, and `RegionSettings.Save()` runs once for
//!   it. [`ObjectEvent::SaveSettings`] reports that save; the caller writes the
//!   settings row.
//! - `ModifySceneObject` (779), which is part 5a's
//!   [`OwnerResolver::modify_scene_object`].
//! - `AddRestoredSceneObject(sceneObject, true, false)` (781), which reports
//!   [`ObjectEvent::Place`]. `attachToBackup` true and `alreadyPersisted` false
//!   are the two arguments that join the group to the backup, so the next
//!   periodic save persists it where it stands; the caller's commit takes the
//!   dirty mark they leave.
//!
//! The tail (791-808) logs the loaded, replaced, skipped and ignored counts and
//! then, when a live telehub matched no loaded object, warns, zeroes the
//! telehub and clears the spawn points with no save. [`ObjectLoad`] carries
//! those counts and that outcome; [`SceneObjects`] carries the state the caller
//! applies.
//!
//! Placement itself — the position clamp `AddRestoredSceneObject` runs
//! (`SceneGraph.cs` 293-362, [`crate::arrival::clamp_position`]), the local id
//! allocation, the runtime commit (`StoredScene::commit_solo` and
//! `commit_link`), the viewer updates and the store write — is the caller's,
//! one [`ObjectEvent::Place`] at a time, so a large archive is applied over as
//! many frames as the caller budgets. Nothing here touches the scene graph or
//! the database, and the owner rewrite is the only `await` in the loop.

use std::collections::{HashMap, HashSet};

use ferroan_diag::{Kind, OAR_OBJECT_XML_BYTES, OAR_OBJECTS, refuse};
use uuid::Uuid;

use super::{OarReport, OarSource, SimulatorRegion, load_oar_with};
use crate::oar_owners::{OwnerLookups, OwnerResolver};
use crate::objects::ObjectGroup;
use crate::settings::SpawnPoint;

/// `objects/` members one load parses. Pin8 has no bound. The same value as
/// `oar.parcels`.
pub const MAX_OAR_OBJECTS: usize = 65_536;
/// Bytes in all the `objects/` members of one load. Pin8 has no bound. The
/// same value as `oar.object-bytes` on one member and `oar.parcel-xml-bytes`.
pub const MAX_OAR_OBJECT_XML_BYTES: usize = 64 * 1024 * 1024;

/// `Constants.MinSimulationHeight` and `Constants.MaxSimulationHeight`.
const MIN_SIMULATION_HEIGHT: f32 = -100.0;
const MAX_SIMULATION_HEIGHT: f32 = 50_000.0;

/// The options `LoadObjects` reads, as the constructor and the console's
/// dictionary leave them.
#[derive(Clone, Copy, Debug)]
pub struct ObjectOptions {
    /// `RegionInfo.RegionSizeX` and `RegionSizeY` of the region loading. The
    /// displacement clip reads them (750-752).
    pub region_size: [u32; 2],
    /// `m_incomingRegionSize`: the archived region's size, half of which is the
    /// rotation centre (721-722). The control file's `region_size` when it
    /// carries one, otherwise the destination region's.
    pub incoming_size: [f32; 2],
    /// `--merge`.
    pub merge: bool,
    /// `--mergeReplaceObjects` (key `mReplaceObjects`).
    pub merge_replace_objects: bool,
    /// `--no-objects` (key `no-objects`).
    pub no_objects: bool,
    /// `--displacement`, in metres.
    pub displacement: [f32; 3],
    /// `--rotation`, in degrees. The console clamps it to ±359.
    pub rotation: f32,
    /// `m_boundingOrigin` (248-259).
    pub bounding_origin: [f32; 3],
    /// `m_boundingSize` (262-281), after the clip to the destination region.
    pub bounding_size: [f32; 3],
    /// `m_boundingBox`.
    pub bounding_box: bool,
}

impl ObjectOptions {
    /// The request constructor's own state for one region (248-250): the origin
    /// at `MinSimulationHeight`, the size at the region's sides and the
    /// simulation height range, and no bounding box until an option arrives.
    pub fn new(region_size: [u32; 2]) -> Self {
        Self {
            region_size,
            incoming_size: [region_size[0] as f32, region_size[1] as f32],
            merge: false,
            merge_replace_objects: false,
            no_objects: false,
            displacement: [0.0; 3],
            rotation: 0.0,
            bounding_origin: [0.0, MIN_SIMULATION_HEIGHT, 0.0],
            bounding_size: [
                region_size[0] as f32,
                region_size[1] as f32,
                MAX_SIMULATION_HEIGHT - MIN_SIMULATION_HEIGHT,
            ],
            bounding_box: false,
        }
    }

    /// `bounding-origin`, as `ArchiverModule` inserts it: always present, and
    /// `Vector3.Zero` unless `--bounding-origin` parsed. Its presence sets
    /// `m_boundingBox` whatever it holds and whether or not it differs from the
    /// constructor's origin (Q216a's finding, which is why a default console
    /// load is bounded and its origin's Z is 0 rather than −100).
    pub fn with_bounding_origin(mut self, origin: [f32; 3]) -> Self {
        self.bounding_origin = origin;
        self.bounding_box = true;
        self
    }

    /// `bounding-size`, as `ArchiverModule` inserts it: always present, and
    /// `float.MaxValue` in Z unless `--bounding-size` parsed. A side that is not
    /// positive, or is larger than the destination region's, becomes the
    /// region's side; `m_boundingBox` takes the option only when what is left
    /// differs from the box the constructor built.
    pub fn with_bounding_size(mut self, size: [f32; 3]) -> Self {
        let built = self.bounding_size;
        let mut size = size;
        let mut clip = false;
        for axis in 0..2 {
            // NaN is neither, and stays.
            if size[axis] <= 0.0 || size[axis] > built[axis] {
                size[axis] = built[axis];
                clip = true;
            }
        }
        if clip {
            tracing::info!(
                "[ARCHIVER]: The bounding cube specified is larger than the destination region! Clipping to <{}, {}, {}>.",
                size[0],
                size[1],
                size[2]
            );
        }
        if size != built {
            self.bounding_box = true;
        }
        self.bounding_size = size;
        self
    }
}

/// One scene's live state `LoadObjects` reads, and the state it leaves for the
/// caller to apply.
#[derive(Clone, Debug, Default)]
pub struct SceneObjects {
    /// `Scene.RegionInfo.RegionSettings.TelehubObject`.
    pub telehub: Uuid,
    /// The spawn points `ClearSpawnPoints` (808) empties when the telehub
    /// matched no loaded object.
    pub spawn_points: Vec<SpawnPoint>,
    /// The root ids the scene graph holds (`Scene.Entities`, group entities
    /// only), in entity order. The merge collision test reads it, and the load
    /// keeps it mirroring them: a clear empties it, a merge replace drops the
    /// id it deleted, and every placement joins it. The caller's scene is not
    /// edited here — it applies the events — so a caller that refuses a delete
    /// or a place leaves this list ahead of its own scene, and the next load's
    /// collision test answers as the pin's `Entities` would only if the caller
    /// applied the event.
    pub roots: Vec<Uuid>,
}

/// One archived object the load will place.
#[derive(Clone, Debug)]
pub struct OarObject {
    /// The group after the transform, [`reset_group_ids`] and the owner
    /// rewrite. Its root uuid is new.
    pub group: ObjectGroup,
    /// The root id the member carried, before the reset. A stored-row compare
    /// folds this onto the new id.
    pub archived_root: Uuid,
}

/// What the load asks the caller to do, in the pin's order.
#[derive(Clone, Debug)]
pub enum ObjectEvent {
    /// `scene.DeleteAllSceneObjects()` (556), before the scene's first object.
    Clear,
    /// `scene.DeleteSceneObject(oldSog, false)` (704), under `--merge` with
    /// `--mergeReplaceObjects`.
    Delete {
        /// The live root the archived object's id collided with.
        root: Uuid,
    },
    /// `RegionSettings.TelehubObject = sceneObject.UUID` then `Save()`
    /// (774-775). The caller writes the settings row.
    SaveSettings {
        /// The new telehub id, the placed object's.
        telehub: Uuid,
    },
    /// `AddRestoredSceneObject(sceneObject, true, false)` (781) took the group.
    Place(OarObject),
}

/// The load's result: the walk's report, the events, and the counts the tail
/// logs.
#[derive(Debug)]
pub struct ObjectLoad {
    /// `load_oar_with`'s report, with an abort's text in `error`.
    pub report: OarReport,
    /// The events, in the pin's order. Empty when the walk kept no member or
    /// stopped before the per-scene tail.
    pub events: Vec<ObjectEvent>,
    /// `sceneObjectsLoadedCount` (783) over every scene: the groups
    /// `AddRestoredSceneObject` took.
    pub loaded: usize,
    /// `mergeskip` (702) over every scene: the archived objects whose id the
    /// scene already held.
    pub mergeskip: usize,
    /// `ignoredObjects` (792) over every scene: the kept members the placement
    /// transform skipped (576-586, 591-603) and a root id zero or already held
    /// (629); a member that read to no group is the abort at 514, not a skip.
    pub ignored: usize,
    /// The live telehub id when no loaded object matched it (804-808): the
    /// caller logs the warning, zeroes the telehub and clears the spawn points,
    /// with no save. `None` when the telehub was zero to begin with, when a
    /// loaded object matched it, or when the load stopped before a scene's tail.
    pub telehub_missing: Option<Uuid>,
    /// The member that read to no group, and the abort text the pin's
    /// `NullReferenceException` produces (700, 710, 570-576). `None` when every
    /// kept member parsed.
    pub unreadable: Option<String>,
}

fn refuse_limit(id: &'static str, max: usize, observed: usize) -> Option<String> {
    if observed <= max {
        return None;
    }
    let configured = u64::try_from(max).unwrap_or(u64::MAX);
    let observed = u64::try_from(observed).unwrap_or(u64::MAX);
    refuse(id, Kind::Hard, configured, observed, "oar-load");
    Some(format!("oar limit {id}"))
}

/// `DearchiveRegion`'s objects branch (475-479 and 549-577) plus `LoadObjects`
/// (678-810) for one archive.
///
/// `live` is the caller's per-scene state, seeded at region startup. The load
/// reads each scene's `telehub`, `spawn_points` and `roots`, leaves the tail's
/// outcome on the scene, and returns the events for the caller to apply to the
/// scene graph and the store.
///
/// A walk error places nothing: `DearchiveRegion`'s catch (524-530) returns
/// before the per-scene tail, so the members the walk read before it never
/// reach `LoadObjects`. That is the opposite of [`super::settings::load_oar_settings`],
/// whose members are applied inline in the walk loop; the difference is the
/// pin's, and this module follows it.
pub async fn load_oar_objects<L: OwnerLookups>(
    resolver: &mut OwnerResolver<L>,
    root: &SimulatorRegion,
    scenes: &[SimulatorRegion],
    bytes: &[u8],
    source: OarSource,
    live: &mut HashMap<Uuid, SceneObjects>,
    options: &ObjectOptions,
) -> ObjectLoad {
    let walk = Walk {
        root,
        scenes,
        bytes,
        source,
        objects_max: MAX_OAR_OBJECTS,
        bytes_max: MAX_OAR_OBJECT_XML_BYTES,
    };
    load_within(resolver, &walk, live, options).await
}

/// The archive a load walks, and the two bounds it counts over. The bounds are
/// fields so a test can trip either without building an archive that large.
struct Walk<'a> {
    root: &'a SimulatorRegion,
    scenes: &'a [SimulatorRegion],
    bytes: &'a [u8],
    source: OarSource,
    objects_max: usize,
    bytes_max: usize,
}

/// [`load_oar_objects`] with the walk supplied.
async fn load_within<L: OwnerLookups>(
    resolver: &mut OwnerResolver<L>,
    walk: &Walk<'_>,
    live: &mut HashMap<Uuid, SceneObjects>,
    options: &ObjectOptions,
) -> ObjectLoad {
    let mut load = ObjectLoad {
        report: load_oar_with(
            walk.root,
            walk.scenes,
            walk.bytes,
            walk.source,
            |_, _, _, relative, use_entry| {
                use_entry && !options.no_objects && relative.starts_with("objects/")
            },
        ),
        events: Vec::new(),
        loaded: 0,
        mergeskip: 0,
        ignored: 0,
        telehub_missing: None,
        unreadable: None,
    };
    // A walk error never reaches LoadObjects (524-530).
    if load.report.error.is_some() {
        return load;
    }
    // One context per scene a member resolved to, in the order the walk met
    // them. `sceneContexts` is a dictionary keyed by region id, so its
    // enumeration order is the insertion order. The context is created before
    // the branch that files the member (465-472), so a scene whose only members
    // are `settings/`, `terrains/` or `assets/` — and one the walk resolved with
    // `--no-objects` set — still gets a tail run, with an empty object list.
    let mut order: Vec<Uuid> = Vec::new();
    let mut by_scene: HashMap<Uuid, Vec<usize>> = HashMap::new();
    let mut kept = 0usize;
    let mut xml_bytes = 0usize;
    for (index, entry) in load.report.entries.iter().enumerate() {
        if let Some(scene) = entry.scene_id
            && !order.contains(&scene)
        {
            order.push(scene);
        }
        if !entry.use_entry || options.no_objects || !entry.relative.starts_with("objects/") {
            continue;
        }
        kept += 1;
        xml_bytes = xml_bytes.saturating_add(entry.body.len());
        if let Some(scene) = entry.scene_id {
            by_scene.entry(scene).or_default().push(index);
        }
    }
    if let Some(error) = refuse_limit(OAR_OBJECTS, walk.objects_max, kept) {
        load.report.error = Some(error);
        return load;
    }
    if let Some(error) = refuse_limit(OAR_OBJECT_XML_BYTES, walk.bytes_max, xml_bytes) {
        load.report.error = Some(error);
        return load;
    }
    for scene in order {
        let Some(state) = live.get_mut(&scene) else {
            // C# cannot represent this state: a matched scene always has its
            // RegionInfo. A caller that did not seed the scene is an internal
            // error; stop as an uncaught throw would.
            load.report.error = Some(format!(
                "[ARCHIVER]: Aborting load with error in archive file: the load has no live \
                 objects for scene {scene}"
            ));
            return load;
        };
        if !options.merge {
            load.events.push(ObjectEvent::Clear);
            // `DeleteAllSceneObjects` empties the scene's group entities, so the
            // list mirrors them: a later merge load's collision test must not
            // still see the roots this one deleted.
            state.roots.clear();
        }
        let indices: &[usize] = by_scene.get(&scene).map_or(&[], Vec::as_slice);
        let (events, counters) = load_scene(resolver, &load.report, indices, state, options).await;
        load.events.extend(events);
        load.loaded += counters.loaded;
        load.mergeskip += counters.mergeskip;
        load.ignored += counters.ignored;
        if counters.unreadable.is_some() {
            load.unreadable = counters.unreadable;
            load.report.error = counters.abort;
            break;
        }
        load.telehub_missing = counters.telehub_missing.or(load.telehub_missing);
    }
    load
}

/// What one scene's `LoadObjects` counted and decided.
#[derive(Debug, Default)]
struct SceneCounters {
    loaded: usize,
    mergeskip: usize,
    ignored: usize,
    telehub_missing: Option<Uuid>,
    /// The member that read to no group.
    unreadable: Option<String>,
    /// The abort text that member produces.
    abort: Option<String>,
}

/// `LoadObjects` over one scene's members, in archive order. The members are
/// read from the walk's report by index, so no body is copied. Returns the
/// events and the counts; an unreadable member stops the whole load, as the
/// pin's `NullReferenceException` does.
async fn load_scene<L: OwnerLookups>(
    resolver: &mut OwnerResolver<L>,
    report: &OarReport,
    indices: &[usize],
    state: &mut SceneObjects,
    options: &ObjectOptions,
) -> (Vec<ObjectEvent>, SceneCounters) {
    let mut events: Vec<ObjectEvent> = Vec::new();
    let mut counters = SceneCounters::default();
    tracing::info!(
        "[ARCHIVER]: Loading {} scene objects.  Please wait.",
        indices.len()
    );
    let rot = axis_angle_z(rotation_radians(options.rotation));
    let mut old_telehub = state.telehub;
    let bounding_extent = [
        options.bounding_origin[0] + options.bounding_size[0],
        options.bounding_origin[1] + options.bounding_size[1],
        options.bounding_origin[2] + options.bounding_size[2],
    ];
    // The ids the scene holds while this load runs: the caller's list plus
    // every object this load already placed, which `TryGetSceneObjectGroup`
    // (700) also sees.
    let mut held: HashSet<Uuid> = state.roots.iter().copied().collect();
    let mut placed_roots: Vec<Uuid> = Vec::new();

    for &index in indices {
        let entry = &report.entries[index];
        // `Encoding.UTF8.GetString` on the member, then `FromXml2Format`.
        let text = String::from_utf8_lossy(&entry.body);
        let Some(mut group) = crate::from_xml2(&text) else {
            // The pin dereferences the null it was handed (700 under a merge,
            // 710 always) and its `NullReferenceException` reaches
            // `DearchiveRegion`'s catch.
            counters.unreadable = Some(format!(
                "Object reference not set to an instance of an object. ({})",
                entry.path
            ));
            counters.abort = Some(
                "[ARCHIVER]: Error loading parcels or objects :Object reference not set to an \
                 instance of an object."
                    .to_string(),
            );
            // The throw leaves the scene exactly as the last successful member
            // did, so the roots placed before it stay held and the tail — the
            // counts, the telehub check — never runs (570-576).
            state.roots.extend(placed_roots.iter().copied());
            return (events, counters);
        };
        let archived_root = root_id(&group).unwrap_or(Uuid::nil());
        if options.merge && held.contains(&archived_root) {
            counters.mergeskip += 1;
            if options.merge_replace_objects {
                events.push(ObjectEvent::Delete {
                    root: archived_root,
                });
                held.remove(&archived_root);
                // `DeleteSceneObject` (704) takes it out of `Entities`, so the
                // list loses it with the rest of the deleted roots.
                state.roots.retain(|root| *root != archived_root);
            } else {
                continue;
            }
        }
        let mut position = absolute_position(&group);
        if options.rotation != 0.0 {
            // The rotation centre is the incoming region's middle, and the
            // pin's `m_rotationCenter.Z` stays 0 (721-722, 138).
            let centre = [
                options.incoming_size[0] * 0.5,
                options.incoming_size[1] * 0.5,
                0.0,
            ];
            if let Some(root) = group.parts.first_mut() {
                // `RootPart.RotationOffset = rot * GroupRotation`, and
                // `GroupRotation` is the root's own `RotationOffset`
                // (`SceneObjectGroup.cs` 634-638), which is what XML2 reads.
                root.rotation = crate::obb::quat_mul(rot, root.rotation);
            }
            let offset = [
                position[0] - centre[0],
                position[1] - centre[1],
                position[2] - centre[2],
            ];
            // `offset *= rot` is OpenMetaverse's `Vector3 * Quaternion`.
            let offset = crate::obb::rotate_vec(offset, rot);
            position = [
                centre[0] + offset[0],
                centre[1] + offset[1],
                centre[2] + offset[2],
            ];
        }
        if options.bounding_box {
            if position[0] < options.bounding_origin[0]
                || position[0] >= bounding_extent[0]
                || position[1] < options.bounding_origin[1]
                || position[1] >= bounding_extent[1]
                || position[2] < options.bounding_origin[2]
                || position[2] >= bounding_extent[2]
            {
                counters.ignored += 1;
                continue;
            }
            // Only X and Y move; the pin never adjusts Z here (744-745).
            position[0] -= options.bounding_origin[0];
            position[1] -= options.bounding_origin[1];
        }
        if options.displacement != [0.0; 3] {
            position[0] += options.displacement[0];
            position[1] += options.displacement[1];
            position[2] += options.displacement[2];
            if position[0] < 0.0
                || position[0] >= options.region_size[0] as f32
                || position[1] < 0.0
                || position[1] >= options.region_size[1] as f32
                || position[2] < MIN_SIMULATION_HEIGHT
                || position[2] > MAX_SIMULATION_HEIGHT
            {
                counters.ignored += 1;
                continue;
            }
        }
        set_absolute_position(&mut group, position);

        let is_telehub = archived_root == old_telehub && !old_telehub.is_nil();
        reset_group_ids(&mut group);
        if is_telehub {
            let Some(new_root) = root_id(&group) else {
                continue;
            };
            // One save per load: the pin zeroes its own `oldTelehubUUID`
            // (776), so a second object cannot match.
            old_telehub = Uuid::nil();
            state.telehub = new_root;
            events.push(ObjectEvent::SaveSettings { telehub: new_root });
        }
        resolver.modify_scene_object(&mut group).await;
        // `AddRestoredSceneObject` answers false for a zero uuid and for an id
        // the scene graph already holds (`SceneGraph.cs` 451-463). The reset
        // gave every part a fresh random id, so only a zero can still collide.
        let Some(root) = root_id(&group) else {
            counters.ignored += 1;
            continue;
        };
        if root.is_nil() || held.contains(&root) {
            counters.ignored += 1;
            continue;
        }
        held.insert(root);
        placed_roots.push(root);
        counters.loaded += 1;
        events.push(ObjectEvent::Place(OarObject {
            group,
            archived_root,
        }));
    }

    tracing::info!(
        "[ARCHIVER]: Loaded {} scene objects to the scene",
        counters.loaded
    );
    if counters.mergeskip > 0 {
        if options.merge_replace_objects {
            tracing::info!(
                "[ARCHIVER]:     Replaced {} scene objects",
                counters.mergeskip
            );
        } else {
            tracing::info!(
                "[ARCHIVER]:     Skipped {} scene objects that already existed in the scene",
                counters.mergeskip
            );
        }
    }
    // `ignoredObjects` (792) is computed, not counted, and the pin computes it
    // in `int`: a `--mergeReplaceObjects` load that replaces one of two members
    // counts it once as `mergeskip` and once as loaded, so the subtraction goes
    // negative and the warning is not written. `saturating_sub` keeps that, and
    // `ObjectLoad::ignored` stays the count of members this load actually
    // skipped, which is what a caller reads.
    let skipped = indices
        .len()
        .saturating_sub(counters.loaded)
        .saturating_sub(counters.mergeskip);
    if skipped > 0 {
        tracing::warn!("[ARCHIVER]:     Ignored {skipped} possible out of bounds");
    }
    if !old_telehub.is_nil() {
        tracing::warn!("[ARCHIVER]: Telehub object not found: {old_telehub}");
        state.telehub = Uuid::nil();
        state.spawn_points.clear();
        counters.telehub_missing = Some(old_telehub);
    }
    state.roots.extend(placed_roots.iter().copied());
    (events, counters)
}

/// The group's root uuid: `parts[0].uuid`, which is `SceneObjectGroup.UUID`.
fn root_id(group: &ObjectGroup) -> Option<Uuid> {
    group.parts.first().map(|part| part.uuid)
}

/// `SceneObjectGroup.AbsolutePosition`'s getter (934): the root's group
/// position, which every part shares.
fn absolute_position(group: &ObjectGroup) -> [f32; 3] {
    group
        .parts
        .first()
        .map(|part| part.group_position)
        .unwrap_or([0.0; 3])
}

/// `SceneObjectGroup.AbsolutePosition`'s setter (935-1003): the root's group
/// position, which the pin writes to the root and then to every other part.
///
/// Its crossing branch (938-955) cannot be taken here. `LoadObjects` sets the
/// position at 759, before `AddRestoredSceneObject` at 781 attaches the group,
/// so `Scene` is still null and the test at 938 fails on its first clause. The
/// displacement clip has already kept X and Y inside the region and Z inside the
/// simulation range, and `AttachToScene` allocates the local ids this does not.
fn set_absolute_position(group: &mut ObjectGroup, position: [f32; 3]) {
    for part in &mut group.parts {
        part.group_position = position;
    }
}

/// `LoadObjects`' degrees to radians (683-686), which is f32 throughout:
/// `MathF.PI` is a float constant and `m_rotation` is a float, so the product and
/// the division are both f32, widened to a double at 684 and cast straight back to
/// float at 686. [`ObjectOptions::rotation`] holds degrees, as the console's
/// `--rotation` does, and the conversion happens here and nowhere else.
fn rotation_radians(degrees: f32) -> f32 {
    (std::f32::consts::PI * degrees) / 180.0
}

/// `Quaternion.CreateFromAxisAngle(0, 0, 1, radians)` as OpenMetaverse builds
/// it: the axis scaled by half the angle, and the cosine of half the angle as
/// the scalar. `tools/oar-objects-oracle` records the quaternion the pinned
/// library returns for each case's `--rotation`, and
/// `the_rotation_is_the_pins_own_axis_angle_quaternion` compares this against it.
fn axis_angle_z(radians: f32) -> [f32; 4] {
    let half = radians / 2.0;
    [0.0, 0.0, half.sin(), half.cos()]
}

/// `SceneObjectGroup.ResetIDs` (3971-3983) over `SceneObjectPart.ResetIDs`
/// (3242-3249) and `SceneObjectPartInventory.ResetInventoryIDs` (165-205).
///
/// Every part takes a random uuid and keeps its link number; its local id goes
/// to 0, and the scene graph reallocates those when it commits the group. Every
/// task-inventory item takes a random id with both its parent ids set to its
/// part's new uuid, so a link, a script's item id and an attachment reference
/// inside one object stay consistent, and the item's own `ParentPartID` and
/// `ParentID` — which the pin sets to the same value — never point at an id the
/// reset abandoned.
///
/// A part whose inventory holds items also takes its inventory serial up twice,
/// because `SceneObjectPart.ResetIDs` assigns the uuid through the property
/// setter, whose `Inventory?.ResetObjectID()` (`SceneObjectPart.cs` 686)
/// increments at `SceneObjectPartInventory.cs` 225, and then calls
/// `ResetInventoryIDs`, which increments again at 201. The serial matters
/// because 0 is the pin's empty-inventory sentinel: `RequestInventoryFile`
/// (1529-1533) sends an empty task inventory and returns while it is 0, before
/// it looks at the items, so a placed part that kept it would answer the viewer,
/// and the object writer, as a part with no inventory. A part with no items
/// keeps the serial it arrived with — both increments sit behind a count-zero
/// return, at 215-219 and 171-175. Each increment wraps as the pin's unchecked
/// `uint` `++` does, the way the link path's own inventory reset wraps (Q71).
/// `tools/oar-objects-oracle` records both ends of it: the linkset's two
/// occupied parts at 4 against the 2 the pin's own parse left them, and its
/// middle part at 0 either side.
///
/// Three things the pin does here are not ported, each with its owner:
/// `++PseudoCRC` (3248), because the backup stamps a fresh CRC on every part it
/// writes (`crate::persist::stamp_backup_copy`) and a stored row never carries
/// the loaded one; `HasInventoryChanged = true` (202), the dirty mark
/// `attachToBackup` leaves and the caller's commit takes; and the script-index
/// rebuild (191), because Ferroan finds a part's scripts by their inventory type
/// and keeps no second index.
pub fn reset_group_ids(group: &mut ObjectGroup) {
    for part in &mut group.parts {
        part.uuid = Uuid::new_v4();
        part.local_id = 0;
        if part.items.is_empty() {
            continue;
        }
        for item in &mut part.items {
            item.item_id = Uuid::new_v4();
            item.parent_id = part.uuid;
            item.parent_part_id = part.uuid;
        }
        // The two increments `ResetIDs` takes on a part that holds items, in the
        // order it takes them: the uuid assignment's `ResetObjectID` at 225 and
        // `ResetInventoryIDs` at 201.
        let serial = part.inventory_serial.unwrap_or(0);
        part.inventory_serial = Some(serial.wrapping_add(1).wrapping_add(1));
    }
}

#[cfg(test)]
mod tests;
