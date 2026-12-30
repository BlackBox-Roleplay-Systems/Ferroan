// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q721's (P5.52a) revocation walk on a hand-built scene: which of an avatar's
//! Experience grants a cause ends, which it leaves, and the one link between the
//! parcel-entry cause and the walk that no other run witnesses.
//!
//! The walk is `ExperienceModule.UpdateScriptExperiencePerms` (656–699) and the
//! grant end is `EndExperienceGrant` (701–719) at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, ported in
//! `frame/scene_experience_revoke.rs`. The pin's two callers are the pin's two
//! causes and the third has none: the parcel entry, raised by
//! `LandManagementModule.EventManagerOnClientMovement` (536–554, the raise at
//! 550) and subscribed in `AddRegion` (75) with its handler at 78–81, and the
//! block, reached inside `SetExperiencePermissions` at 382 after `if(updated)`
//! (370) and `if (!allow)` (377). A change to either of the estate's lists or to
//! the parcel's entries has **no trigger**: both are read fresh at 660 and 662
//! inside every call, so it lands at the next entry or the next block, which is
//! what `a_change_to_the_estates_lists_lands_at_the_next_parcel_entry` shows by
//! changing them between two entries and by showing that changing them alone ends
//! nothing.
//!
//! What these cases witness is the row's third build point — another avatar's
//! grant, another Experience, an ordinary permission request, two causes coming
//! together — and the first cause, through the walk's own four reads and through
//! the crossing wiring. They do **not** witness the post's two arguments: a
//! hand-built scene holds `FrameScriptClock::idle()` and so no script thread, and
//! `post_experience_denied` answers at its `thread.as_ref()` guard without
//! posting. The reason 4 and the reason 17 are `XP_ERROR_NOT_PERMITTED` and
//! `XP_ERROR_NOT_PERMITTED_LAND`, the pin's literals at 704, and
//! `experience_revoke`'s own unit tests hold them to those numbers; what the walk
//! leaves is the cleared grant, which is what every case here reads.
//! [docs/found/Q721.md](../../../../../docs/found/Q721.md) records the split and
//! what is still pending.
//!
//! The grant injection is the same one Q809's cases use and Q482b's note
//! describes: `perms_granter` and `perms_mask` are runtime-only words with no
//! production writer of the Experience mask on main, because the pin's two
//! writers of 408628 (`LSL_Api.cs` 19003–19006 and 19057–19067) are inside P4.G5.2
//! (Q444)'s reach and this row is barred from it. The item's `experience_id` is a
//! **stored** column (`objects.rs` 361) and is set here like one.

use super::*;
use crate::experience_revoke::EXPERIENCE_GRANT_MASK;
use crate::parcels::access::EXPERIENCE_ALLOW;
use crate::parcels::{LandAccess, ParcelMap};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// The recorded part and item, distinct from every other set's.
const REVOKE_PART: u128 = 0x7210_0001;
const REVOKE_ITEM: u128 = 0x7210_0011;
/// The avatar the grants belong to, and the second avatar whose grant must
/// survive every case here.
const REVOKE_AGENT: u128 = 0x7210_0021;
const REVOKE_OTHER: u128 = 0x7210_0031;
/// The allowed or blocked Experience, and the second one that must survive.
const REVOKE_EXP: u128 = 0x7210_0041;
const REVOKE_EXP2: u128 = 0x7210_0051;
/// The owner every part carries (Program.cs `Owner`), as Q809's rig sets it.
const REVOKE_OWNER: u128 = 0x3333;

/// `SlConst.PERMISSION_TRIGGER_ANIMATION` (`SlConst.cs` 221 at Pin10): an
/// ordinary permission bit and not `408628`, so a grant carrying it is an
/// ordinary grant on the parcel path and an Experience grant on the block path
/// whatever its mask — `ExperienceModule.cs` 680–681's own comment.
const REVOKE_TRIGGER: i32 = 16;

/// Where the avatar stands when the case does not care which parcel it is in:
/// the middle of the 256 m region. This lands in the **east** half, not on the
/// border between the two — [`ParcelMap::at_metres`] truncates to a whole metre
/// and indexes a four-metre cell, so x = 128 is cell 32, and
/// [`ParcelMap::test_east_west`] fills cell `x < 64 / 2` with local id 1 and every
/// cell past it with local id 2.
///
/// Which half that is cannot change any case's answer today, because every case
/// that stands here installs [`no_rows`], which carries no access row in either
/// half. A case that puts a row in one of them must stand on [`WEST`] or [`EAST`]
/// and not here.
const STILL: [f32; 3] = [128.0, 128.0, 25.0];
/// The east half of [`split`]'s map, and the west one 128 m further on.
const EAST: [f32; 3] = [192.0, 128.0, 25.0];
const WEST: [f32; 3] = [64.0, 128.0, 25.0];

fn part_uuid() -> Uuid {
    Uuid::from_u128(REVOKE_PART)
}

fn item_uuid() -> Uuid {
    Uuid::from_u128(REVOKE_ITEM)
}

fn agent_uuid() -> Uuid {
    Uuid::from_u128(REVOKE_AGENT)
}

fn other_uuid() -> Uuid {
    Uuid::from_u128(REVOKE_OTHER)
}

fn experience_uuid() -> Uuid {
    Uuid::from_u128(REVOKE_EXP)
}

fn experience2_uuid() -> Uuid {
    Uuid::from_u128(REVOKE_EXP2)
}

/// One stored part holding the script item under the test's id, with the grant
/// the case names — the pin's `ApiCallRig.Grant` writes the two words the same
/// way (ApiCallRig.cs 59–64) and Q809's replay injects them the same way. The
/// item's `experience_id` is a stored column and is set as one.
fn revoke_part(granter: Uuid, mask: i32, experience: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid();
    part.owner_id = Uuid::from_u128(REVOKE_OWNER);
    part.name = "Q721 part".to_owned();
    let mut script = crate::xml::blank_item(1);
    script.item_id = item_uuid();
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    script.perms_granter = granter;
    script.perms_mask = mask;
    script.experience_id = experience;
    part.items.push(script);
    part
}

/// The region's experience permission cache as a stand-in: one agent's allowed
/// ids and nothing else. The production implementation is `ExperienceClient`'s
/// `impl ferroan_scene::ExperienceAllowed`, installed on the frame at the
/// region's startup; the walk reads only this one method (`ExperienceModule.cs`
/// 664), so a stand-in answers the whole of what it needs, and an agent the
/// stand-in never saw answers empty as the pin's 664 false branch does.
#[derive(Default)]
struct StubCache {
    rows: Vec<(Uuid, Vec<Uuid>)>,
}

impl StubCache {
    fn row(agent: Uuid, allowed: Vec<Uuid>) -> Arc<Self> {
        Arc::new(Self {
            rows: vec![(agent, allowed)],
        })
    }

    /// A cache that never saw the agent, which is the pin's `ContainsKey` false
    /// branch at 664.
    fn empty() -> Arc<Self> {
        Arc::new(Self::default())
    }
}

impl crate::ExperienceAllowed for StubCache {
    fn allowed_experiences(&self, agent: Uuid) -> Vec<Uuid> {
        self.rows
            .iter()
            .find(|(known, _)| *known == agent)
            .map(|(_, ids)| ids.clone())
            .unwrap_or_default()
    }
}

/// The scene the cases walk: the stored part, the cache, the parcel map, and the
/// avatar landed where the case says.
///
/// The avatar is part of the rig and not of each case because 658 reads its
/// position and a walk with no presence for the agent ends before it reads
/// anything — 658 asks for the land under `avatar.AbsolutePosition` and the
/// pin's block path has already answered that with its `TryGetScenePresence`
/// (380). A case that landed nobody would assert "the grant stands" for the wrong
/// reason and pass under a mutation of the walk. The three calls are the ones
/// Q569d's crossing case and Q798's ban cases run on a hand-built scene.
fn revoke_scene(
    part: ObjectPart,
    parcels: Option<Arc<ParcelMap>>,
    cache: Arc<StubCache>,
    agent: Uuid,
    where_: [f32; 3],
) -> Scene {
    let mut scene = scene_with_group(vec![part]);
    scene.parcels = parcels;
    // The pin's `AddRegion` 70-71 at Pin10 subscribes `OnAvatarEnteringNewParcel`
    // at 75 only when `m_Enabled` is true, and the rig's region has the module on
    // — `false` is what a region with no `[Experience]` section reaches, and
    // `a_disabled_region_revokes_nothing_on_a_parcel_entry` is the case that sets
    // it. The gate is on the subscription and not on the walk, so the nineteen
    // cases below that call the walk directly are unaffected either way; setting
    // it here rather than in the two crossing cases is what stops a third one
    // from passing through a gate it never chose.
    scene.experience_module = true;
    scene.experience_allowed = Some(cache);
    let (_feed, _open) = open_viewer_flags(&mut scene, agent, true, 1 << 7);
    arrive_in(&mut scene, agent, where_);
    arm_initial(&mut scene, agent);
    scene
}

/// The stored item's grant, read back after a walk.
fn grant_of(scene: &Scene) -> (Uuid, i32) {
    let local = scene
        .objects
        .root_of_uuid(part_uuid())
        .expect("the stored part resolved");
    scene
        .objects
        .part_item_grant(local, item_uuid())
        .expect("the item carries a grant row")
}

/// The estate's two lists the pin reads at 660. The estate's third list —
/// `blocked_experiences` — is set nowhere here and read nowhere by the walk,
/// which is 660's own shape and `experience_revoke`'s doc records it.
fn estate(scene: &mut Scene, allowed: Vec<Uuid>, key: Vec<Uuid>) {
    scene.region_info.estate.allowed_experiences = allowed;
    scene.region_info.estate.key_experiences = key;
}

/// The two halves with the walk's own split: west is local id 1 below x = 128 and
/// east is local id 2 above it, and `rows` names the Experience ids each half's
/// access list carries. A row's `AgentID` is an Experience id and not a person —
/// the pin's comment at 648 says the two flags "need to be added to the existing
/// AccessList enum!" — so the row's agent is the experience the parcel admits,
/// and `expires` is unread at 662 and zero here.
fn split(rows: (Vec<Uuid>, Vec<Uuid>)) -> Arc<ParcelMap> {
    let owner = Uuid::from_u128(REVOKE_OWNER);
    let mut map = ParcelMap::test_east_west(owner, 0);
    for (local_id, experiences) in [(1, &rows.0), (2, &rows.1)] {
        let mut parcel = map.by_local_id(local_id).expect("the seeded half").clone();
        for experience in experiences {
            parcel.access.push(LandAccess {
                agent: *experience,
                flags: EXPERIENCE_ALLOW,
                expires: 0,
            });
        }
        map = map.replaced(local_id, parcel).expect("the seeded half");
    }
    Arc::new(map)
}

/// A land map with the walk's own split and no access row in either half: the
/// parcel under the avatar resolves — 662 reads it — and admits nothing, which
/// is the state [`split`]'s two halves are in before a case puts a row in one.
///
/// Every case that is not about 662 installs one. The pin's `GetLandObject`
/// answers null for a point the land map holds no parcel for
/// (`LandManagementModule.cs` 1031-1036 at Pin10) and `ExperienceModule.cs` 662
/// then throws off `land.LandData`, so a rig with no map at all ends every walk
/// at 662 with [`RevokeWalk::NoLand`] and witnesses nothing but that — which is
/// `a_land_lookup_that_finds_no_land_ends_the_walk_before_it_changes_anything`'s
/// case and not these.
fn no_rows() -> Arc<ParcelMap> {
    split((Vec::new(), Vec::new()))
}

/// One half's access row carrying flags the case names, for 662's equality.
fn split_with(flags: u32) -> Arc<ParcelMap> {
    let owner = Uuid::from_u128(REVOKE_OWNER);
    let map = ParcelMap::test_east_west(owner, 0);
    let mut east = map.by_local_id(2).expect("the seeded east half").clone();
    east.access.push(LandAccess {
        agent: experience_uuid(),
        flags,
        expires: 0,
    });
    Arc::new(map.replaced(2, east).expect("the seeded east half"))
}

/// An allowed Experience keeps the grant it gave (666's intersection holds and
/// 677's test is false), which is the case every other one turns on.
#[test]
fn an_allowed_experience_keeps_the_grant_it_gave() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, vec![experience_uuid()], Vec::new());
    assert_eq!(
        grant_of(&scene),
        (agent_uuid(), EXPERIENCE_GRANT_MASK),
        "the grant stands before the walk"
    );
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (agent_uuid(), EXPERIENCE_GRANT_MASK),
        "677: `!allowed.Contains(item.ExperienceID)` is false, so 678 does not run"
    );
}

/// The estate's second list is in the union with the first (660), so an
/// Experience the estate holds as a key is allowed like an allowed one.
#[test]
fn a_key_experience_is_allowed_like_an_allowed_one() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, Vec::new(), vec![experience_uuid()]);
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (agent_uuid(), EXPERIENCE_GRANT_MASK),
        "660: `AllowedExperiences.Union(KeyExperiences)`"
    );
}

/// The parcel's own entry admits an Experience the estate does not list (662),
/// and the walk reads it under the avatar's position: the avatar stands in the
/// east half, which carries the row, and the grant survives.
#[test]
fn the_parcels_own_entry_admits_an_experience_the_estate_does_not_list() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(split((Vec::new(), vec![experience_uuid()]))),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        EAST,
    );
    estate(&mut scene, Vec::new(), Vec::new());
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (agent_uuid(), EXPERIENCE_GRANT_MASK),
        "662 and 666: the east half's row admits the Experience and the cache holds it"
    );
}

/// The same walk with the avatar in the half that carries no row ends the grant,
/// which is what makes the case above a reading of the parcel and not of the
/// estate.
#[test]
fn a_parcel_with_no_entry_ends_the_grant_the_estate_does_not_list() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(split((Vec::new(), vec![experience_uuid()]))),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        WEST,
    );
    estate(&mut scene, Vec::new(), Vec::new());
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "677–678: the west half carries no row, so 666's intersection is empty"
    );
}

/// 662 is an equality against the allow bit and not a bit test, so a row carrying
/// 8 with another bit admits nothing and a row carrying the block bit alone
/// admits nothing. All three are here because a `flags & 8 != 0` would pass the
/// case above and fail this one, and the pin refuses all three.
#[test]
fn a_row_carrying_the_allow_bit_with_another_admits_nothing() {
    for flags in [8u32 | 1, 0x10, 8 | 0x10] {
        let mut scene = revoke_scene(
            revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
            Some(split_with(flags)),
            StubCache::row(agent_uuid(), vec![experience_uuid()]),
            agent_uuid(),
            EAST,
        );
        estate(&mut scene, Vec::new(), Vec::new());
        scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
        assert_eq!(
            grant_of(&scene),
            (Uuid::nil(), 0),
            "flags {flags:#x}: the pin compares `(int)x.Flags == ACCESS_LIST_ALLOWED`"
        );
    }
}

/// An Experience the avatar's cache does not hold is not allowed, whatever the
/// estate and the parcel say (666's second half), and an agent the cache never
/// saw has every grant revoked — the pin's `Enumerable.Empty<UUID>()` at 664's
/// false branch.
#[test]
fn an_experience_the_cache_does_not_hold_is_revoked_and_an_unseen_agent_loses_every_grant() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience2_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, vec![experience_uuid()], Vec::new());
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "664 and 666: the estate allows it and the cache does not hold it"
    );

    let mut unseen = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::empty(),
        agent_uuid(),
        STILL,
    );
    estate(
        &mut unseen,
        vec![experience_uuid()],
        vec![experience_uuid()],
    );
    unseen.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&unseen),
        (Uuid::nil(), 0),
        "664's false branch: an empty allowed set fails 666 for every id"
    );
}

/// 664's false branch as the frame actually holds it: **no cache installed at
/// all**, which is the state a refused install leaves and the one
/// `crates/ferroan-region/src/startup.rs`'s warning names. The walk reads
/// `self.experience_allowed.as_ref().map(..).unwrap_or_default()`, so the `None`
/// arm answers the empty set, 666 fails for every id the estate and the parcel
/// name, and every grant the avatar gave ends on this entry.
///
/// This is not the same fact as the case above and does not replace it: there a
/// cache is installed and disagrees, here the seam is absent, which is a
/// different arm of an `Option` and the one a region that failed to install
/// reaches. A stub returning an empty list witnesses neither — a test's own
/// `ExperienceAllowed` asserted against itself exercises no production code —
/// which is why the trait file's `an_unseen_agent_answers_empty` was dropped
/// rather than kept beside this.
#[test]
fn a_frame_with_no_cache_installed_revokes_every_grant_on_the_next_entry() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    // The estate allows it and the row the cache holds allows it too, so the one
    // thing left that can end the grant is the seam being absent.
    estate(&mut scene, vec![experience_uuid()], Vec::new());
    scene.experience_allowed = None;
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "664's false branch with no cache installed: the grant ends whatever \
         the estate and the cache's own row say"
    );
}

/// The avatar leaves during the lookup: the scene holds no presence for the
/// agent by the time the walk is called. The pin guards this twice over, and
/// [docs/found/Q721.md](../../../../../docs/found/Q721.md) records both —
/// 380's `TryGetScenePresence(avatar_id, out scenePresence)` on the block path,
/// and the walk's own first statement, which reads the position off the presence
/// 658 asks and so cannot proceed without one. The pin is handed an
/// `IScenePresence` and cannot meet the absence; Ferroan keys the walk on the
/// agent and meets it at
/// `frame/scene_experience_revoke.rs`'s `let Some(position) = … else { return }`.
///
/// The state around the walk is one that would end the grant **were it to run**:
/// no parcel is installed, so 662 finds no access row; the estate's two lists are
/// empty, so 660's union is empty; and the cache holds the Experience under
/// another agent, so 664 answers nothing for this one and 666's intersection is
/// empty. 675 then matches the mask and the granter, 677 finds the item's
/// Experience excluded and 678 ends it. A port that dropped the guard ends the
/// grant here and this case fails, which is the whole of what it witnesses: the
/// absence stops the walk before it reads anything, and the grant stands.
#[test]
fn an_avatar_the_scene_does_not_hold_leaves_every_grant_standing() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(other_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, Vec::new(), Vec::new());
    let agent = agent_uuid();
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "the grant stands before the avatar goes"
    );
    // 380's own state on the block path: the scene no longer holds the agent.
    scene.presences.remove(&agent);
    scene.update_script_experience_perms(agent, false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "the walk's first statement returns without reading anything, so the \
         estate, the parcel and the cache's own row — every one of them a state \
         that would end the grant — are never read"
    );
}

/// 675 and 683's granter test: a grant another avatar gave is not this avatar's
/// to end, on either path. The pin's `item.PermsGranter == avatar.UUID` appears
/// in both branches and this is the case that would notice if either lost it.
#[test]
fn another_avatars_grant_is_left_alone_on_both_paths() {
    let mut parcel = revoke_scene(
        revoke_part(other_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::empty(),
        agent_uuid(),
        STILL,
    );
    estate(&mut parcel, Vec::new(), Vec::new());
    parcel.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&parcel),
        (other_uuid(), EXPERIENCE_GRANT_MASK),
        "675: the granter is another avatar, so 677's branch is not this avatar's"
    );

    let mut block = revoke_scene(
        revoke_part(other_uuid(), REVOKE_TRIGGER, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), Vec::new()),
        agent_uuid(),
        STILL,
    );
    estate(&mut block, Vec::new(), Vec::new());
    block.update_script_experience_perms(agent_uuid(), true, experience_uuid());
    assert_eq!(
        grant_of(&block),
        (other_uuid(), REVOKE_TRIGGER),
        "683: the block path's fourth conjunct fails on another avatar's granter"
    );
}

/// An ordinary permission grant is not an Experience grant on the parcel path:
/// 675 compares the mask for equality with 408628 and a trigger-animation bit is
/// not it, and the `else if` at 682 needs `via_agent`, which a parcel entry does
/// not carry. This is the row's "no ordinary permission request is touched".
#[test]
fn an_ordinary_grant_is_left_alone_on_the_parcel_path() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), REVOKE_TRIGGER, experience_uuid()),
        Some(no_rows()),
        StubCache::empty(),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, Vec::new(), Vec::new());
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (agent_uuid(), REVOKE_TRIGGER),
        "675's equality and 682's `via_agent`: neither branch reaches an ordinary grant"
    );

    // The same item and the same empty cache on the block path with a different
    // Experience named: 682's third conjunct fails and the ordinary grant still
    // stands.
    let mut other = revoke_scene(
        revoke_part(agent_uuid(), REVOKE_TRIGGER, experience2_uuid()),
        Some(no_rows()),
        StubCache::empty(),
        agent_uuid(),
        STILL,
    );
    estate(&mut other, Vec::new(), Vec::new());
    other.update_script_experience_perms(agent_uuid(), true, experience_uuid());
    assert_eq!(
        grant_of(&other),
        (agent_uuid(), REVOKE_TRIGGER),
        "682: the item's Experience is not the blocked one"
    );
}

/// 682's first two conjuncts, each on its own. The pin's two callers never
/// produce the combinations these cases use — 80 passes `false, UUID.Zero` and
/// 382 passes `true, experience_id` — so dropping either conjunct would still
/// agree with the pin at both call sites, and only a case that drives the walk
/// into a combination the pin's own callers cannot reach tells the two apart.
/// Both are here because they fail differently: without `via_agent` a parcel
/// entry that named a blocked experience would end an ordinary grant, and
/// without the nil test a block that named nothing would end every grant the
/// avatar gave at a non-zero mask.
#[test]
fn the_block_branch_needs_both_the_cause_and_a_named_experience() {
    // `via_agent` false, a blocked experience named, and an item at a mask 675's
    // equality refuses: 682's first conjunct is the only thing standing between
    // this walk and an ordinary grant ended by a cause that was not a block.
    let mut parcel = revoke_scene(
        revoke_part(agent_uuid(), REVOKE_TRIGGER, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut parcel, vec![experience_uuid()], Vec::new());
    parcel.update_script_experience_perms(agent_uuid(), false, experience_uuid());
    assert_eq!(
        grant_of(&parcel),
        (agent_uuid(), REVOKE_TRIGGER),
        "682's `via_agent`: a parcel entry is not a block, whatever it names"
    );

    // `via_agent` true, no experience named, and an item carrying no experience
    // of its own — an ordinary grant, which is what a nil `ExperienceID` means.
    // 682's second conjunct is the only thing standing between this walk and
    // every such grant ended by a block that named nothing.
    let mut named = revoke_scene(
        revoke_part(agent_uuid(), REVOKE_TRIGGER, Uuid::nil()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), Vec::new()),
        agent_uuid(),
        STILL,
    );
    estate(&mut named, vec![experience_uuid()], Vec::new());
    named.update_script_experience_perms(agent_uuid(), true, Uuid::nil());
    assert_eq!(
        grant_of(&named),
        (agent_uuid(), REVOKE_TRIGGER),
        "682's `blockedExperience != UUID.Zero`: a block that names no experience ends nothing"
    );
}

/// 680–686: a block ends every grant the avatar gave to a script of the blocked
/// Experience **whatever mask** the engine recorded, because the item carries no
/// other mark of an Experience grant. Three masks other than the pin's 408628 are
/// here, and the estate allows the Experience in every one so 675's branch is
/// taken and 677's test is false — which is the only way to see 682's own five
/// conjuncts do the work. The mask the engine records for a grant this region
/// made is 408628, and that one is the next case's, because 682 is the `else` of
/// 675 and cannot reach it.
#[test]
fn a_block_ends_the_blocked_experience_s_grant_whatever_the_mask() {
    for mask in [REVOKE_TRIGGER, 1, -1] {
        let mut scene = revoke_scene(
            revoke_part(agent_uuid(), mask, experience_uuid()),
            Some(no_rows()),
            StubCache::row(agent_uuid(), vec![experience_uuid()]),
            agent_uuid(),
            STILL,
        );
        estate(&mut scene, vec![experience_uuid()], Vec::new());
        scene.update_script_experience_perms(agent_uuid(), true, experience_uuid());
        assert_eq!(
            grant_of(&scene),
            (Uuid::nil(), 0),
            "682–685 with mask {mask}: a block ends it whatever the mask"
        );
    }

    // 683's `item.PermsMask != 0`: a mask of zero is not a grant, and the block
    // path leaves the row as it found it. The assertion is the granter *staying*
    // the agent, which is what witnesses the conjunct: drop it and the branch
    // runs, 707 nils the granter and the words read `(nil, 0)` instead.
    let mut none = revoke_scene(
        revoke_part(agent_uuid(), 0, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut none, vec![experience_uuid()], Vec::new());
    none.update_script_experience_perms(agent_uuid(), true, experience_uuid());
    assert_eq!(
        grant_of(&none),
        (agent_uuid(), 0),
        "683's fifth conjunct: a zero mask is not a grant, so the row is left as it was"
    );
}

/// 682 is the `else` of 675, so an item the engine granted this region at the
/// pin's own mask 408628 never reaches the block branch: 675's equality matched,
/// 677's test is the only thing that runs, and the two branches cannot both
/// decide one item. That is invisible in production, because 375 writes the
/// blocked Experience's `false` into the cache **before** 382's walk and 664
/// reads only the `true` entries — so the blocked Experience is always absent
/// from `allowed` on the block path and 677 ends what 682 would. This case holds
/// the cache's `true` for the blocked Experience, a state production cannot
/// produce from the block cause, and shows both halves of that: the grant is not
/// ended by 682, and the same walk with the Experience out of the cache ends it
/// through 677. A port that flattened the `else if` into two independent `if`s
/// fails the first half.
#[test]
fn the_block_branch_is_the_else_of_the_mask_equality_and_never_beside_it() {
    let mut beside = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut beside, vec![experience_uuid()], Vec::new());
    beside.update_script_experience_perms(agent_uuid(), true, experience_uuid());
    assert_eq!(
        grant_of(&beside),
        (agent_uuid(), EXPERIENCE_GRANT_MASK),
        "675 matched, so 677 ran and found the Experience allowed: 682 is not reached"
    );

    let mut through = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), Vec::new()),
        agent_uuid(),
        STILL,
    );
    estate(&mut through, vec![experience_uuid()], Vec::new());
    through.update_script_experience_perms(agent_uuid(), true, experience_uuid());
    assert_eq!(
        grant_of(&through),
        (Uuid::nil(), 0),
        "the same walk with 664's entry gone: 666 excludes it and 677–678 end it"
    );
}

/// A block names one Experience and ends no other (682's third conjunct), which
/// is the row's "no permission of another experience ... is touched".
#[test]
fn a_block_leaves_another_experience_s_grant_alone() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience2_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience2_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, vec![experience2_uuid()], Vec::new());
    scene.update_script_experience_perms(agent_uuid(), true, experience_uuid());
    assert_eq!(
        grant_of(&scene),
        (agent_uuid(), EXPERIENCE_GRANT_MASK),
        "677 is false — the cache allows it — and 682's Experience test fails"
    );
}

/// The two causes coming together end the grant once and leave it ended. Both
/// branches zero the same two words (707–708), so a second run matches neither:
/// 675's mask equality is false on a zero mask and 683's `PermsMask != 0` is too.
/// The walk is idempotent and this is the case that would notice if it were not.
#[test]
fn two_causes_together_end_the_grant_once_and_the_walk_is_idempotent() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), REVOKE_TRIGGER, experience_uuid()),
        Some(no_rows()),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, vec![experience_uuid()], Vec::new());
    // The block first, which is the cause that fires on a mask the parcel path
    // would not touch.
    scene.update_script_experience_perms(agent_uuid(), true, experience_uuid());
    assert_eq!(grant_of(&scene), (Uuid::nil(), 0), "the block ended it");
    // Then the parcel entry, with the Experience now allowed so 677 is false
    // twice over.
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "707–708 already zeroed both words, so neither branch matches a second time"
    );
    // And a third run on the parcel path with the Experience *not* allowed, so
    // the only thing standing between this case and a re-end is the zero mask.
    estate(&mut scene, Vec::new(), Vec::new());
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "675's equality refuses a zero mask, so an ended grant is never ended again"
    );
}

/// The parcel-entry cause reaches the walk through the crossing wiring, and not
/// only through a direct call: `note_parcel_crossings` is the raiser
/// (`LandManagementModule.cs` 550) and the subscription is `AddRegion`'s at 75,
/// so this is the one link between the cause and the walk that no other run
/// witnesses. The avatar arrives in the east half, which carries the row, and
/// walks 128 m west across the line into the half that carries none.
#[test]
fn the_parcel_entry_cause_reaches_the_walk_through_the_crossing_wiring() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(split((Vec::new(), vec![experience_uuid()]))),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        EAST,
    );
    estate(&mut scene, Vec::new(), Vec::new());
    let agent = agent_uuid();
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "the grant stands before the entry"
    );
    // 128 m west of the rig's own 192: past `MOVEMENT_SQ`'s half metre and
    // across the line at x = 128 into the parcel of local id 1.
    scene.presences.get_mut(&agent).unwrap().pose.position = WEST;
    crate::frame::note_parcel_crossings(&mut scene);
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "75 and 78–81 subscribe and call, 662 reads the parcel the avatar entered \
         and 677–678 end the grant, with `via_agent` false as 80's own argument"
    );
}

/// The third cause: a change to the estate's lists or to the parcel's entries has
/// no trigger, so it lands at the next parcel entry and not before. The avatar
/// stands in the west half, which carries no row, and the estate's list is what
/// admits the Experience; the list goes, nothing is raised, and the grant stands.
/// The avatar then walks into the east half, which carries the row, and the entry
/// reads the lists as they now stand — the estate's gone, the parcel's there —
/// and the grant still stands, because 660 is a union and not an intersection.
/// Then the parcel's row goes too and the next entry ends it.
#[test]
fn a_change_to_the_estates_lists_lands_at_the_next_parcel_entry() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(split((Vec::new(), vec![experience_uuid()]))),
        StubCache::row(agent_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        WEST,
    );
    estate(&mut scene, vec![experience_uuid()], Vec::new());
    let agent = agent_uuid();
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "the grant stands before anything is changed"
    );

    // The estate's list goes, and nothing is raised: the avatar stands still, so
    // no entry happens and the grant stands.
    estate(&mut scene, Vec::new(), Vec::new());
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "660 and 662 are read inside every call and no call has run: the change \
         has no trigger, which is why `AddRegion`'s one subscription (75) and \
         `LandManagementModule`'s movement raiser (550) are the whole of it"
    );

    // The avatar walks east into the half that carries the row. The estate's list
    // is gone, but 662's parcel entry still admits the Experience and the cache
    // still holds it, so the grant stands.
    scene.presences.get_mut(&agent).unwrap().pose.position = EAST;
    crate::frame::note_parcel_crossings(&mut scene);
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "660's union: the parcel's row alone admits it, with the estate's lists empty"
    );

    // The parcel's row goes too, and the next entry ends the grant.
    scene.parcels = Some(split((Vec::new(), Vec::new())));
    scene.presences.get_mut(&agent).unwrap().pose.position = WEST;
    crate::frame::note_parcel_crossings(&mut scene);
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "the next entry reads the lists as they stand and ends the grant"
    );
}

/// The cache the walk reads is the one installed and not a copy of it: this case
/// records what the walk asked and answers from the record, so a walk that read a
/// mirror of the region's cache instead — or one that read it twice, or not at
/// all — fails it. The recording stands behind a `Mutex` because the trait takes
/// `&self` and the frame thread is not the thread the region wrote the rows on.
#[test]
fn the_walk_reads_the_cache_through_the_installed_trait() {
    let seen = Arc::new(Mutex::new(Vec::<Uuid>::new()));
    struct Recording {
        seen: Arc<Mutex<Vec<Uuid>>>,
    }
    impl crate::ExperienceAllowed for Recording {
        fn allowed_experiences(&self, agent: Uuid) -> Vec<Uuid> {
            self.seen.lock().unwrap().push(agent);
            vec![experience_uuid()]
        }
    }
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::empty(),
        agent_uuid(),
        STILL,
    );
    estate(&mut scene, vec![experience_uuid()], Vec::new());
    scene.experience_allowed = Some(Arc::new(Recording {
        seen: Arc::clone(&seen),
    }));
    scene.update_script_experience_perms(agent_uuid(), false, Uuid::nil());
    assert_eq!(
        *seen.lock().unwrap(),
        vec![agent_uuid()],
        "664: exactly one read of the agent's entry per walk"
    );
    assert_eq!(
        grant_of(&scene),
        (agent_uuid(), EXPERIENCE_GRANT_MASK),
        "and the answer it read is the one that keeps the grant"
    );
}

/// Q721's review FIX 1: a region whose `[Experience]` module is off revokes
/// nothing on a parcel entry, however stored the grant is.
///
/// `AddRegion` (`ExperienceModule.cs` 70-71 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) returns before it subscribes
/// `OnAvatarEnteringNewParcel` at 75 when `m_Enabled` is false, and
/// `RegionLoaded` 95-96 returns before it registers the caps, resolves the
/// service or subscribes `OnNewClient`, so nothing ever fills the permission
/// cache either. The state around the walk is one that would end the grant
/// **were it to run** — the parcel under the avatar carries no row, the estate's
/// two lists are empty, and the cache holds the Experience under another agent,
/// so 666's intersection is empty and 678 ends it — and the only thing between
/// that and a resident of a disabled region losing a persisted grant is the
/// subscription. The case therefore drives the raiser and not the walk: a direct
/// call cannot see the gate, because the gate is on whether the handler is
/// subscribed and not on what the handler does.
#[test]
fn a_disabled_region_revokes_nothing_on_a_parcel_entry() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(other_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        EAST,
    );
    estate(&mut scene, Vec::new(), Vec::new());
    // The one thing the rig does not set for itself: `m_Enabled` false, which is
    // what a region with no `[Experience]` section reaches (`Initialise` 47-48
    // returns with the field at its 35 initial value) and what
    // `experience_caps::enabled` answers off the same config.
    scene.experience_module = false;
    let agent = agent_uuid();
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "the grant stands before the entry"
    );
    // The same 128 m west the case above walks, into the half that carries no
    // row, so the crossing is noted and the raiser runs.
    scene.presences.get_mut(&agent).unwrap().pose.position = WEST;
    crate::frame::note_parcel_crossings(&mut scene);
    assert_eq!(
        grant_of(&scene),
        (agent, EXPERIENCE_GRANT_MASK),
        "70-71 return before 75's subscription, so a disabled region has no \
         handler to run and the grant stands however every read below it would \
         have ended it"
    );
}

/// The same entry with the module on, which is the case above's control and the
/// reason it is not vacuous: the rig's `experience_module = true` and the same
/// 128 m west end the grant through the same raiser.
#[test]
fn an_enabled_region_revokes_on_the_same_parcel_entry() {
    let mut scene = revoke_scene(
        revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
        Some(no_rows()),
        StubCache::row(other_uuid(), vec![experience_uuid()]),
        agent_uuid(),
        EAST,
    );
    estate(&mut scene, Vec::new(), Vec::new());
    let agent = agent_uuid();
    scene.presences.get_mut(&agent).unwrap().pose.position = WEST;
    crate::frame::note_parcel_crossings(&mut scene);
    assert_eq!(
        grant_of(&scene),
        (Uuid::nil(), 0),
        "the subscription 75 makes is what the case above withholds, and with it \
         the entry ends the grant exactly as `the_parcel_entry_cause_reaches_the_\
         walk_through_the_crossing_wiring` records"
    );
}

/// Q721's review FIX 2: a walk whose land lookup finds nothing changes nothing,
/// on either cause, and answers [`RevokeWalk::NoLand`] so its caller can.
///
/// The pin's 658 `GetLandObject` answers null for a point the land map holds no
/// parcel for — `LandManagementModule.cs` 1031-1036 at Pin10, the border
/// crossing the comment at 1033-1034 names — and for a region that loaded no
/// land at all (1041-1042) and for a hole in `m_landIDList` (1050-1052). 662's
/// `land.LandData` then throws before `ForEachSOG` at 668, so no item is visited
/// and no grant changes; `fixtures/experience/revoke.json`'s missing-land case
/// records the grant standing and no event posted.
///
/// Every read below the walk is one that would end the grant were it to run: the
/// estate allows the Experience, the cache holds it, 675 matches the mask and the
/// granter, and the parcel under the avatar carries no row. A walk that carried
/// on with estate rows alone — which is what continuing past a failed lookup
/// amounts to, 662's list being empty — ends it here and this case fails.
#[test]
fn a_land_lookup_that_finds_no_land_ends_the_walk_before_it_changes_anything() {
    // The three nulls, in the pin's order: a point outside the region's land,
    // which is the border crossing, and a region that loaded no land map at all.
    for parcels in [Some(no_rows()), None] {
        let mut scene = revoke_scene(
            revoke_part(agent_uuid(), EXPERIENCE_GRANT_MASK, experience_uuid()),
            parcels,
            StubCache::row(agent_uuid(), vec![experience_uuid()]),
            agent_uuid(),
            EAST,
        );
        estate(&mut scene, vec![experience_uuid()], Vec::new());
        let agent = agent_uuid();
        // 658 reads the position off the presence, and the pin's null comes from
        // the point and not from the agent: the avatar is present and standing
        // past the region's edge, which is where `LandManagementModule` 1031
        // answers null.
        scene.presences.get_mut(&agent).unwrap().pose.position = [300.0, 128.0, 25.0];
        assert_eq!(
            scene.update_script_experience_perms(agent, false, Uuid::nil()),
            RevokeWalk::NoLand,
            "658 answered null and 662's `land.LandData` threw, so the walk \
             stopped before 668"
        );
        assert_eq!(
            grant_of(&scene),
            (agent, EXPERIENCE_GRANT_MASK),
            "the parcel cause changes nothing, as `fixtures/experience/revoke.json`'s \
             missing-land case records"
        );
        // The block cause reaches the same null through the same read, and the
        // region turns this answer into the pin's 500
        // (`SimpleStreamHandler.cs` 98-101). 682's branch is the one a block
        // runs, so it is walked too on the state that just failed: the grant is
        // the avatar's, names the blocked Experience and carries a non-zero
        // mask, and every conjunct holds.
        assert_eq!(
            scene.update_script_experience_perms(agent, true, experience_uuid()),
            RevokeWalk::NoLand,
            "the block cause meets the same null at the same read"
        );
        assert_eq!(
            grant_of(&scene),
            (agent, EXPERIENCE_GRANT_MASK),
            "and it changes nothing either, so the stored block stands and the \
             grant is ended by the next cause that finds land"
        );
    }
}
