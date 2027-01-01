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
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `LandObject.SendLandObjectOwners`' two collections for one parcel: the
//! owner-to-prim-count map and the group list the reply's `IsGroupOwned` bit
//! reads (`LandObject.cs` 1792-1840 at Pin10 `7dbaf74dd6`).
//!
//! Both come from `primsOverMe`, the parcel's list of scene object groups. The
//! object-owners request rebuilds it before the reply:
//! `LandManagementModule.ClientOnParcelObjectOwnerRequest` (1711-1727) triggers
//! `TriggerParcelPrimCountUpdate` at 1725, whose handler
//! (1195-1211) clears every parcel's record (`ResetOverMeRecords`,
//! 1125-1133), then adds every scene entity that is a `SceneObjectGroup` and
//! is neither deleted nor an attachment to the parcel under its
//! `AbsolutePosition` (`EventManagerOnParcelPrimCountAdd`, 1136-1144). That
//! lookup is `GetLandObject((int)x, (int)y, true)` (972-975 and 1029-1055):
//! the truncating form, which answers null for a point outside the region.
//!
//! This is not `PrimCountModule`'s walk, which [`super::properties::prim_counts`]
//! ports. The pin's recount keeps a group whose root carries
//! `PrimFlags.TemporaryOnRez`, which `PrimCountModule.AddObject` (167-172)
//! drops, and it splits nothing into owner, group and other. The two filters
//! differ at the pin, so they differ here; the tally below keeps the recount's.
//!
//! `!IsDeleted` is a test of its own here, and the pin asks it twice over: the
//! recount walks `m_scene.Entities` (1202), where a group `UnlinkSceneObject`
//! took out is already absent, and then re-tests `IsDeleted` on whatever comes
//! back (1205). Ferroan's admitted groups live in a startup snapshot
//! [`crate::StoredScene::remove_group`] does not shrink — it marks the group's
//! part ids removed and drops the runtime parts and the posed overlay — so a
//! group a delete or a return left the region with is still in `groups`, and a
//! walk over that snapshot has to ask. [`crate::StoredScene::is_removed`]
//! answers that mark, passed in as `deleted` and keyed on the root's local id
//! as the attachment predicate is. A runtime-only object needs no test of its
//! own: it lived only in the runtime set, which `remove_group` empties.
//! `IsAttachment` is read from the registry [`crate::StoredScene::is_attachment`]
//! answers, passed in as `attached`, for both walks: an admitted group by its
//! root's local id and a runtime record by its own [`LivePrim::root`], the key
//! the attachment sets use. That is the shape [`super::properties::select_over`]
//! reads the same fact in, so the two walks that share the rebuild's filters
//! cannot disagree about one.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::properties::{LivePrim, PosedRoot};
use super::{Parcel, ParcelMap};
use crate::objects::ObjectGroup;

/// One parcel's owners, in the order the recount met them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParcelOwners {
    /// One entry per distinct `SceneObjectGroup.OwnerID`, first appearance
    /// first, each carrying that owner's summed `PrimCount`
    /// (`LandObject.cs` 1811-1822).
    pub owners: Vec<OwnerEntry>,
    /// `groups`: every owner id that is its own group id, first appearance
    /// first and each once (`LandObject.cs` 1828-1829).
    pub groups: Vec<Uuid>,
}

/// One owner's row of the map `SendLandObjectOwners` hands the client.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnerEntry {
    /// `SceneObjectGroup.OwnerID`, the root part's owner.
    pub owner: Uuid,
    /// The summed `SceneObjectGroup.PrimCount`, the group's part count
    /// (`SceneObjectGroup.cs` 620-624).
    pub parts: i32,
}

/// The recount over one parcel: [`ParcelOwners`] for every parcel an object
/// lands on.
///
/// The inputs are the ones the [`super::properties::prim_counts`] walk takes,
/// and the overlay rule is the same one: an admitted group reads the posed
/// overlay where the frame has a pose for its root and the stored
/// `GroupPosition`, `OwnerID` and `GroupID` otherwise, and a runtime part reads
/// its own position.
///
/// The overlay carries the owner and the group and not only the position,
/// because `SendLandObjectOwners` reads `obj.OwnerID` and `obj.GroupID` off the
/// group it holds (1807-1829) and a buy leaves the buyer there:
/// `SceneObjectGroup.SetOwner` writes no taint, so the stored snapshot would
/// still answer the seller (`StoredScene::buy_original`, Q656).
/// `shadowed` holds the roots of admitted groups the runtime set has taken
/// over, so those groups count through the live records instead (Q71).
///
/// `deleted` answers `SceneObjectGroup.IsDeleted` for a root local id: a group
/// a delete or a return took out of the region. The pin's recount never meets
/// one twice over — `UnlinkSceneObject` (`Scene.cs` 2992-3015) takes the group
/// out of the scene graph the `Entities` walk reads and marks it, and
/// `TriggerObjectBeingRemovedFromScene` (2971-2974) has already dropped it from
/// every parcel's `primsOverMe` (`LandManagementModule.cs` 1146-1154) — and
/// Ferroan's snapshot keeps the group, so this walk skips it here. Without the
/// skip a deleted admitted root answers its stored owner and part count again,
/// and a bought one answers the seller, whose name the buy left only on the
/// overlay `remove_group` drops (`StoredScene::buy_original`, Q656).
///
/// `attached` answers `SceneObjectGroup.IsAttachment` for a root local id, and
/// both walks read it through it: an admitted group by `root.local_id` and a
/// runtime record by its [`LivePrim::root`]. [`crate::StoredScene::count_inputs`]
/// answers the same registry as the `attached` set it returns, so the fact is
/// read once and not carried on the record twice.
pub(crate) fn object_owners(
    map: &ParcelMap,
    groups: &[ObjectGroup],
    live: &[LivePrim],
    posed: &HashMap<u32, PosedRoot>,
    shadowed: &HashSet<u32>,
    attached: &dyn Fn(u32) -> bool,
    deleted: &dyn Fn(u32) -> bool,
) -> HashMap<Uuid, ParcelOwners> {
    let mut tally = Tally::default();
    for group in groups {
        let Some(root) = group.parts.first() else {
            continue;
        };
        // The pin's own two tests at 1205, in its order, and Ferroan's shadow
        // test between them: a group the runtime set took over counts through
        // its live record (Q71), and one that left the region counts through
        // nothing.
        if deleted(root.local_id) || shadowed.contains(&root.local_id) || attached(root.local_id) {
            continue;
        }
        // `SendLandObjectOwners` 1811 and 1828 read the owner and the group off
        // the group in `primsOverMe`, which a buy has already re-owned, so the
        // overlay answers for both and the stored part only where there is no
        // pose. The position rule beside it is `AddObject`'s.
        let overlay = posed.get(&root.local_id);
        add_owner(
            &mut tally,
            map,
            overlay
                .map(|posed| posed.position)
                .unwrap_or(root.group_position),
            overlay.map(|posed| posed.owner).unwrap_or(root.owner_id),
            overlay.map(|posed| posed.group).unwrap_or(root.group_id),
            i32::try_from(group.parts.len()).unwrap_or(i32::MAX),
        );
    }
    for prim in live {
        // `EventManagerOnParcelPrimCountUpdate` 1205's `!sog.IsAttachment`, read
        // off the registry for the runtime record's root as it is for an
        // admitted group's.
        if attached(prim.root) {
            continue;
        }
        add_owner(
            &mut tally,
            map,
            prim.position,
            prim.owner,
            prim.group,
            prim.parts,
        );
    }
    tally.parcels
}

/// The recount's running state: what [`object_owners`] returns, and the index
/// that keeps each object's contribution O(1).
///
/// `LandObject.SendLandObjectOwners` reads the pin's `Dictionary<UUID, int>` by
/// key (`LandObject.cs` 1811 and 1822) and asks its `List<UUID>` with
/// `Contains` (1828). Ferroan keeps the ordered vectors the reply's block order
/// needs and indexes them here, so the recount over a region of N objects costs
/// O(N) and not O(N × distinct owners): without the index each object rescans
/// its parcel's rows, and a region at `region.objects` with many owners on one
/// parcel would spend that many comparisons on the frame thread. The reply's own
/// membership test is indexed the same way, in [`object_owner_reply`].
#[derive(Default)]
struct Tally {
    /// The maps the reply reads, by parcel id.
    parcels: HashMap<Uuid, ParcelOwners>,
    /// Parcel id to owner to that owner's row in `parcels[..].owners`.
    rows: HashMap<Uuid, HashMap<Uuid, usize>>,
    /// Parcel id to the owners already in `parcels[..].groups`.
    deeded: HashMap<Uuid, HashSet<Uuid>>,
}

/// One object's contribution, as `SendLandObjectOwners`' loop reads it
/// (`LandObject.cs` 1807-1830): the parcel under its position, then the owner's
/// running sum, then the group list.
fn add_owner(
    tally: &mut Tally,
    map: &ParcelMap,
    position: [f32; 3],
    owner: Uuid,
    group: Uuid,
    parts: i32,
) {
    // `GetLandObject((int)x, (int)y, true)`: off the region is null, and the
    // object then belongs to no parcel's list.
    let Some(land) = map.at_metres(position[0], position[1]) else {
        return;
    };
    let parcel = tally.parcels.entry(land.id).or_default();
    let rows = tally.rows.entry(land.id).or_default();
    match rows.get(&owner).copied() {
        // INFALLIBLE: `rows` and `parcel.owners` are written together below, so
        // a key here is always a position in the vector.
        Some(at) => parcel.owners[at].parts = parcel.owners[at].parts.saturating_add(parts),
        None => {
            rows.insert(owner, parcel.owners.len());
            parcel.owners.push(OwnerEntry { owner, parts });
        }
    }
    if owner == group {
        let deeded = tally.deeded.entry(land.id).or_default();
        if deeded.insert(owner) {
            parcel.groups.push(owner);
        }
    }
}

/// `LLClientView.SendLandObjectOwners` (6975-7007): the reply packet for one
/// admitted caller.
///
/// One `Data` block per owner, in the map's order, each with
/// `OnlineStatus = true` — the pin's own literal, behind its
/// `//TODO: fix me later` at 6991 — and `IsGroupOwned` true when the parcel's
/// group id is that owner or the owner is in the group list (6993). A parcel
/// with no objects still sends the packet, with no blocks (7001-7003).
///
/// The block count is the distinct owners over one parcel, so it is bounded by
/// the region's object count (`region.objects`, `MAX_REGION_OBJECTS`) and not
/// by anything the request carries: the request's only field is the parcel's
/// local id. An encoded reply past `udp.datagram` is refused by the circuit
/// (`crates/ferroan-client/src/circuit.rs` `encode_payload`), as every other
/// packet is.
pub fn object_owner_reply(
    parcel: &Parcel,
    owners: &ParcelOwners,
) -> ferroan_protocol::msgs::ParcelObjectOwnersReply {
    // `LLClientView.cs` 6993 asks the pin's `List<UUID>` with `Contains` per
    // block, so the pin pays O(groups) for every one of its blocks. The set is
    // built once here and the whole reply costs O(blocks): `groups` is a subset
    // of the owners, so a region at `region.objects` of self-deeded solos would
    // otherwise spend blocks-squared comparisons on the frame thread before
    // `encode_payload` could refuse the packet. The list stays the pin's, in the
    // order the tally filled it.
    let deeded: HashSet<&Uuid> = owners.groups.iter().collect();
    ferroan_protocol::msgs::ParcelObjectOwnersReply {
        data: owners
            .owners
            .iter()
            .map(
                |entry| ferroan_protocol::msgs::parcel_object_owners_reply::Data {
                    owner_id: entry.owner,
                    is_group_owned: parcel.group == entry.owner || deeded.contains(&entry.owner),
                    count: entry.parts,
                    online_status: true,
                },
            )
            .collect(),
        omitted_trailing_blocks: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: Uuid = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
    const BOB: Uuid = uuid::uuid!("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb");
    const CLUB: Uuid = uuid::uuid!("cccccccc-cccc-cccc-cccc-cccccccccccc");

    /// One stored group: `parts` parts with its root at `position`, owned by
    /// `owner`, deeded to `group_id`, carrying `flags` and root local id `root`.
    fn placed(
        owner: Uuid,
        group_id: Uuid,
        position: [f32; 3],
        parts: usize,
        root: u32,
        flags: u32,
    ) -> ObjectGroup {
        if parts == 0 {
            return ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: Vec::new(),
            };
        }
        let mut head = crate::xml::blank_part();
        head.local_id = root;
        head.owner_id = owner;
        head.group_id = group_id;
        head.group_position = position;
        head.flags = flags;
        let mut pieces = vec![head];
        for index in 1..parts as u32 {
            let mut piece = crate::xml::blank_part();
            piece.local_id = root + index;
            pieces.push(piece);
        }
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: pieces,
        }
    }

    fn live(root: u32, position: [f32; 3], owner: Uuid, group: Uuid, parts: i32) -> LivePrim {
        LivePrim {
            root,
            local_id: root,
            position,
            owner,
            group,
            parts,
            temporary: false,
            selected: false,
        }
    }

    fn rect(owner: Uuid, min_x: i32, max_x: i32, name: &str) -> crate::parcels::ParcelRect {
        crate::parcels::ParcelRect {
            min_x,
            min_y: 0,
            max_x,
            max_y: 256,
            owner,
            group: Uuid::nil(),
            group_owned: false,
            name: name.to_owned(),
        }
    }

    /// The local id a lookup answers, as the parcel's key in the returned map.
    fn id_at(map: &ParcelMap, at: [f32; 2]) -> Uuid {
        map.at_metres(at[0], at[1]).unwrap().id
    }

    /// One parcel's rows, empty when the recount put nothing there.
    fn rows(
        map: &ParcelMap,
        owners: &HashMap<Uuid, ParcelOwners>,
        at: [f32; 2],
    ) -> Vec<OwnerEntry> {
        owners
            .get(&id_at(map, at))
            .map(|parcel| parcel.owners.clone())
            .unwrap_or_default()
    }

    fn nothing(_: u32) -> bool {
        false
    }

    #[test]
    fn a_temporary_root_stays_in_the_recount() {
        let map = ParcelMap::test_cover(ALICE, 0);
        let groups = [placed(
            BOB,
            Uuid::nil(),
            [10.0, 10.0, 0.0],
            2,
            7,
            crate::prim_flags::TEMPORARY_ON_REZ,
        )];
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        // `EventManagerOnParcelPrimCountUpdate`'s own test (1205) excludes a
        // `SceneObjectGroup` that is `IsDeleted` or `IsAttachment` and nothing
        // else, so a root carrying `TemporaryOnRez` is counted here. The
        // fixture's `temporary-on-rez-counted` case records the pin doing the
        // same, and `PrimCountModule.AddObject`'s incremental drop (171-172) is
        // a different method on a different path.
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![OwnerEntry {
                owner: BOB,
                parts: 2
            }]
        );
    }

    #[test]
    fn an_attachment_leaves_both_walks() {
        let map = ParcelMap::test_cover(ALICE, 0);
        let groups = [placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 2, 7, 0)];
        let live = [live(21, [20.0, 20.0, 0.0], CLUB, Uuid::nil(), 3)];
        let attached = |root: u32| root == 7 || root == 21;
        let owners = object_owners(
            &map,
            &groups,
            &live,
            &HashMap::new(),
            &HashSet::new(),
            &attached,
            &nothing,
        );
        // The same test at 1205 excludes the stored attachment, and the live
        // walk reads the same registry through the same predicate for its own
        // root — as `select_over` does for the selection's walk.
        assert!(owners.is_empty(), "{owners:?}");

        // Each half of the predicate is load-bearing on its own: attach only the
        // stored root and the runtime record still lands, attach only the
        // runtime root and the stored group still lands.
        let only_stored = |root: u32| root == 7;
        assert!(
            !object_owners(
                &map,
                &groups,
                &live,
                &HashMap::new(),
                &HashSet::new(),
                &only_stored,
                &nothing,
            )
            .is_empty()
        );
        let only_live = |root: u32| root == 21;
        assert!(
            !object_owners(
                &map,
                &groups,
                &live,
                &HashMap::new(),
                &HashSet::new(),
                &only_live,
                &nothing,
            )
            .is_empty()
        );
    }

    #[test]
    fn a_shadowed_root_counts_through_the_live_record() {
        let map = ParcelMap::test_cover(ALICE, 0);
        let groups = [placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 2, 7, 0)];
        let live = [live(21, [10.0, 10.0, 0.0], CLUB, Uuid::nil(), 3)];
        let shadowed = HashSet::from([7]);
        let owners = object_owners(
            &map,
            &groups,
            &live,
            &HashMap::new(),
            &shadowed,
            &nothing,
            &nothing,
        );
        // Q71: the runtime set took the group over through a link or a delink,
        // so the stored group counts through the live record instead and
        // contributes once. Dropping the `shadowed` test would sum 2 + 3.
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![OwnerEntry {
                owner: CLUB,
                parts: 3
            }]
        );
    }

    /// A group that left the region is in no parcel's list. The pin's recount
    /// walks `m_scene.Entities` (`LandManagementModule.cs` 1202), where
    /// `UnlinkSceneObject` (`Scene.cs` 2992-3015) has already taken the group
    /// out and marked it `IsDeleted` (3009), and 1205 re-tests the mark on
    /// whatever comes back. Ferroan's startup snapshot keeps the group after
    /// `StoredScene::remove_group` marked it, so the walk asks
    /// [`crate::StoredScene::is_removed`]; without the question a deleted or
    /// returned admitted root answers its stored owner and part count again.
    #[test]
    fn a_deleted_root_leaves_the_recount() {
        let map = ParcelMap::test_cover(ALICE, 0);
        let groups = [
            placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 2, 7, 0),
            placed(ALICE, Uuid::nil(), [20.0, 20.0, 0.0], 1, 20, 0),
        ];
        // `remove_group` marked the first group's root and left the snapshot
        // alone; the second group is still in the region.
        let deleted = |root: u32| root == 7;
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &deleted,
        );
        // The survivor's row alone: BOB holds no row and his two parts are in
        // no count. An implementation that kept him answers BOB/2 beside it.
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![OwnerEntry {
                owner: ALICE,
                parts: 1
            }]
        );
        // The mark is what removes him: with nothing marked the same world
        // answers both rows, in the order the recount met them.
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![
                OwnerEntry {
                    owner: BOB,
                    parts: 2
                },
                OwnerEntry {
                    owner: ALICE,
                    parts: 1
                },
            ]
        );
    }

    #[test]
    fn an_object_off_the_region_belongs_to_no_parcel() {
        let map = ParcelMap::test_cover(ALICE, 0);
        let groups = [
            placed(BOB, Uuid::nil(), [300.0, 300.0, 0.0], 1, 7, 0),
            placed(CLUB, Uuid::nil(), [-1.0, 10.0, 0.0], 1, 8, 0),
        ];
        let live = [live(22, [300.0, 10.0, 0.0], ALICE, Uuid::nil(), 4)];
        let owners = object_owners(
            &map,
            &groups,
            &live,
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        // `GetLandObject(x, y, true)`'s bounds rule (1031-1039) is
        // `x >= m_regionSizeX || y >= m_regionSizeY || x < 0 || y < 0`, so both
        // halves answer null and `EventManagerOnParcelPrimCountAdd` (1136-1144)
        // adds nothing for a null land object. The fixture's
        // `off-region-excluded` case records both: x = 300 over the region and
        // x = -1 under it.
        assert!(owners.is_empty(), "{owners:?}");
    }

    #[test]
    fn two_objects_of_one_owner_sum_onto_one_row() {
        let map = ParcelMap::test_cover(ALICE, 0);
        let groups = [
            placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 2, 7, 0),
            placed(ALICE, Uuid::nil(), [20.0, 20.0, 0.0], 1, 20, 0),
        ];
        let live = [live(23, [30.0, 30.0, 0.0], BOB, Uuid::nil(), 3)];
        let owners = object_owners(
            &map,
            &groups,
            &live,
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        // 1811-1822: one row per distinct `OwnerID`, first appearance first,
        // each carrying the summed `PrimCount`. BOB's is one row of 5, not two.
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![
                OwnerEntry {
                    owner: BOB,
                    parts: 5
                },
                OwnerEntry {
                    owner: ALICE,
                    parts: 1
                },
            ]
        );
    }

    #[test]
    fn the_row_index_keeps_every_owner_on_its_own_row() {
        let map = ParcelMap::test_cover(ALICE, 0);
        // Three owners, the first and the last each contributing twice, and the
        // middle owner contributing after the third has been inserted: the
        // index has to hand each owner back the row it was pushed into. An
        // index that always recorded the first row would sum the last object
        // onto BOB's row instead of ALICE's.
        let groups = [
            placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 2, 7, 0),
            placed(ALICE, Uuid::nil(), [20.0, 20.0, 0.0], 1, 20, 0),
            placed(CLUB, Uuid::nil(), [40.0, 40.0, 0.0], 4, 40, 0),
        ];
        let live = [
            live(24, [30.0, 30.0, 0.0], BOB, Uuid::nil(), 3),
            live(25, [50.0, 50.0, 0.0], ALICE, Uuid::nil(), 5),
        ];
        let owners = object_owners(
            &map,
            &groups,
            &live,
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![
                OwnerEntry {
                    owner: BOB,
                    parts: 5
                },
                OwnerEntry {
                    owner: ALICE,
                    parts: 6
                },
                OwnerEntry {
                    owner: CLUB,
                    parts: 4
                },
            ]
        );
    }

    #[test]
    fn a_posed_root_reads_the_overlay_and_the_fallback_reads_the_stored_position() {
        let map = crate::parcels::test_parcel_rects(&[
            rect(ALICE, 0, 128, "west"),
            rect(ALICE, 128, 256, "east"),
        ]);
        let west = id_at(&map, [10.0, 10.0]);
        let east = id_at(&map, [200.0, 10.0]);
        let groups = [placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 1, 7, 0)];

        let mut posed = HashMap::new();
        posed.insert(
            7,
            PosedRoot {
                position: [200.0, 10.0, 0.0],
                // The same owner and group the stored part carries, so what
                // this reads is the position and nothing else.
                owner: BOB,
                group: Uuid::nil(),
            },
        );
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &posed,
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        // The recount keys an object by where it is now, not where it was
        // stored, so a moved root lands on the parcel it is over.
        assert_eq!(
            rows(&map, &owners, [200.0, 10.0]),
            vec![OwnerEntry {
                owner: BOB,
                parts: 1
            }]
        );
        assert!(!owners.contains_key(&west), "{owners:?}");

        let owners = object_owners(
            &map,
            &groups,
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        // With no pose the stored `GroupPosition` is the position
        // (`EventManagerOnParcelPrimCountAdd` 1136-1144 reads `AbsolutePosition`
        // of an unposed group).
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![OwnerEntry {
                owner: BOB,
                parts: 1
            }]
        );
        assert!(!owners.contains_key(&east), "{owners:?}");
    }

    /// A bought root answers the buyer. `SendLandObjectOwners` reads
    /// `obj.OwnerID` and `obj.GroupID` off the group in `primsOverMe`
    /// (1811-1829), and a buy re-owns that group without writing any taint, so
    /// the overlay is the only place the new owner is — `buy_original` leaves
    /// it there, Q656 — and the stored part still carries the seller.
    #[test]
    fn a_bought_root_answers_the_buyer_and_the_group_it_now_carries() {
        let map = crate::parcels::test_parcel_rects(&[rect(ALICE, 0, 256, "one")]);
        let at = [10.0, 10.0];
        // Stored: BOB's solo, deeded to nobody.
        let groups = [placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 1, 7, 0)];

        // The buy left the buyer on the root and the packet-less group id with
        // it (`SceneObjectGroup.SetOwner` 3918-3944 passes
        // `remoteClient.ActiveGroupId`, zero by default; here ALICE is deeded to
        // herself so both halves of the group rule are exercised).
        let mut posed = HashMap::new();
        posed.insert(
            7,
            PosedRoot {
                position: [10.0, 10.0, 0.0],
                owner: ALICE,
                group: ALICE,
            },
        );
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &posed,
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        let parcel = owners
            .get(&id_at(&map, at))
            .expect("the object is over a parcel");
        // 1811-1822: one row, the buyer's. The seller has none, so the reply
        // carries no block for them.
        assert_eq!(
            parcel.owners,
            vec![OwnerEntry {
                owner: ALICE,
                parts: 1
            }]
        );
        // 1828-1829: `obj.OwnerID.Equals(obj.GroupID)` now holds, so the buyer
        // is in the deeded list the reply's `IsGroupOwned` reads.
        assert_eq!(parcel.groups, vec![ALICE]);

        // With no pose the stored owner answers, and a solo is not in the list.
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        let parcel = owners
            .get(&id_at(&map, at))
            .expect("the object is over a parcel");
        assert_eq!(
            parcel.owners,
            vec![OwnerEntry {
                owner: BOB,
                parts: 1
            }]
        );
        assert!(parcel.groups.is_empty(), "{:?}", parcel.groups);
    }

    /// The delete of a bought admitted root is the same hole with the seller's
    /// name in it. `buy_original` writes the buyer onto the posed overlay when
    /// the part is not a runtime prim and leaves the stored part on the seller
    /// (`SceneObjectGroup.SetOwner` 3918-3944 writes no taint), and
    /// `remove_group`'s stored branch drops that overlay with the rest of the
    /// group's. A recount with no deleted test then falls back to the stored
    /// part and answers the seller for a group that is gone.
    #[test]
    fn a_deleted_bought_root_answers_neither_the_buyer_nor_the_seller() {
        let map = ParcelMap::test_cover(ALICE, 0);
        // Stored: BOB's solo. Posed: the buyer, from the real buy.
        let groups = [placed(BOB, Uuid::nil(), [10.0, 10.0, 0.0], 1, 7, 0)];
        let mut posed = HashMap::new();
        posed.insert(
            7,
            PosedRoot {
                position: [10.0, 10.0, 0.0],
                owner: ALICE,
                group: Uuid::nil(),
            },
        );
        let deleted = |root: u32| root == 7;
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &posed,
            &HashSet::new(),
            &nothing,
            &deleted,
        );
        // No row at all: neither the buyer's, who bought it, nor the seller's,
        // who is only left in the snapshot.
        assert!(owners.is_empty(), "{owners:?}");

        // The pose is what answers while the group is in the region, so the
        // emptiness above is the mark's and not the overlay's.
        let owners = object_owners(
            &map,
            &groups,
            &[],
            &posed,
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        assert_eq!(
            rows(&map, &owners, [10.0, 10.0]),
            vec![OwnerEntry {
                owner: ALICE,
                parts: 1
            }]
        );
    }

    #[test]
    fn the_group_bit_reads_both_halves_of_its_rule() {
        let mut parcel = Parcel::estate_land(ALICE, 1);
        parcel.group = CLUB;

        // 6993: `land.GroupID.Equals(owner) || groups.Contains(owner)`. The
        // parcel's own group id is the first half, the owner-deeded list
        // (`LandObject.cs` 1828-1829) the second, and `OnlineStatus` is the
        // pin's own `true` literal behind its `//TODO: fix me later` (6991).
        let owners = ParcelOwners {
            owners: vec![
                OwnerEntry {
                    owner: CLUB,
                    parts: 2,
                },
                OwnerEntry {
                    owner: BOB,
                    parts: 1,
                },
                OwnerEntry {
                    owner: ALICE,
                    parts: 3,
                },
            ],
            groups: vec![CLUB],
        };
        let reply = object_owner_reply(&parcel, &owners);
        let blocks: Vec<(Uuid, bool, i32, bool)> = reply
            .data
            .iter()
            .map(|block| {
                (
                    block.owner_id,
                    block.is_group_owned,
                    block.count,
                    block.online_status,
                )
            })
            .collect();
        assert_eq!(
            blocks,
            vec![
                (CLUB, true, 2, true),
                (BOB, false, 1, true),
                (ALICE, false, 3, true),
            ]
        );
        assert_eq!(reply.omitted_trailing_blocks, 0);

        // The second half alone: an owner deeded to its own group over a parcel
        // with no group of its own. `deeded-object-sets-the-group-bit`.
        parcel.group = Uuid::nil();
        let deeded = ParcelOwners {
            owners: vec![OwnerEntry {
                owner: BOB,
                parts: 1,
            }],
            groups: vec![BOB],
        };
        assert!(object_owner_reply(&parcel, &deeded).data[0].is_group_owned);

        // The first half alone, with an empty list: the parcel's own group id.
        // `group-owned-parcel-sets-the-group-bit`.
        parcel.group = ALICE;
        let owned = ParcelOwners {
            owners: vec![OwnerEntry {
                owner: ALICE,
                parts: 1,
            }],
            groups: Vec::new(),
        };
        assert!(object_owner_reply(&parcel, &owned).data[0].is_group_owned);
    }

    #[test]
    fn an_empty_tally_still_builds_a_packet_with_no_blocks() {
        let parcel = Parcel::estate_land(ALICE, 1);
        // 6999-7003 and 7006: an admitted caller over a parcel with nothing on
        // it still gets the packet, with `Array.Empty<DataBlock>()`. This is
        // the one thing that separates "admitted, nothing over it" from a
        // refusal, which sends nothing at all
        // (`empty-parcel-replies-with-no-blocks`).
        let reply = object_owner_reply(&parcel, &ParcelOwners::default());
        assert!(reply.data.is_empty());
        assert_eq!(reply.omitted_trailing_blocks, 0);

        let map = ParcelMap::test_cover(ALICE, 0);
        let owners = object_owners(
            &map,
            &[],
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &nothing,
            &nothing,
        );
        assert!(owners.is_empty(), "{owners:?}");
    }
}
