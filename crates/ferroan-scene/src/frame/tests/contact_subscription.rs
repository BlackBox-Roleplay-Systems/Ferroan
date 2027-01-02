// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q932 (P4.20d3d) review FIX 1: the second disjunct of the pin's subscribe
//! test, and the two workers it decides.
//!
//! `SceneObjectPart.UpdatePhysicsSubscribedEvents` (`SceneObjectPart.cs`
//! 5415-5449 at Pin10 `7dbaf74dd6`) subscribes a part to the worker's contact
//! reports when `hassound || CombinedEvents != 0` (5439), where
//! `CombinedEvents` is the part's own aggregated script mask merged with its
//! root's (5425-5429) and cut by the part's kind (5432-5437). Ferroan carried
//! the first disjunct and only the first: `crate::stored_scene`'s `scene_prim`
//! derives `ScenePrim::wants_contact_events` from `hassound`, which needs the
//! physics flag, so a part that is **not** physical and holds no collision
//! sound was never subscribed and was never told of a contact at all — a
//! scripted door that is not physical says nothing, however many handlers its
//! state declares. `frame/scene_contact_subscription.rs` is the other half, and
//! this file is what holds it to the pin.
//!
//! Four things are witnessed and each redds on a different wrong
//! implementation.
//!
//! - **The cut table**
//!   (`the_three_masks_cut_the_subscription_by_the_kind_of_part`) takes nine
//!   parts through the pin's three-way cut and answers the gate each one earns.
//!   Every expectation is the pin's rule stated over the engine's own event
//!   numbering, and no row reads the masks the production module carries: the
//!   words the test publishes are built here from `ObjectEvent::index`, spelled
//!   the way `SharedRuntime::ANYTOUCH` spells the touch trio, so the comparison
//!   is the pin's 5432-5437 against the engine's indices and not the code
//!   against itself. Row one is the pre-FIX answer for a static part — a part
//!   with no script and no sound is not subscribed — and the phantom and
//!   detector rows are the two cuts the needed mask does not have, which a cut
//!   over all six bits everywhere would answer the other way round.
//! - **The gate moves on the word and not on the placement**
//!   (`the_contact_subscription_gate_follows_the_scripts_published_word`) reads
//!   `Scene::physics_placed`'s own record before and after a word moves: down
//!   while nothing holds a script, up on the pass after the thread publishes,
//!   and still up on a pass with nothing moved. That last is what makes the
//!   signal level-triggered rather than a per-pass re-derivation, and the
//!   record read here is the one the worker's prims are diffed against.
//! - **A static scripted part is struck by a physical one through the real
//!   worker**
//!   (`a_static_scripted_part_is_told_of_a_contact_by_a_physical_part_that_falls_on_it`),
//!   which is the review's first case and the one no hand-built delivery can
//!   stand in for: the frame places both bodies, Jolt reports the contact, the
//!   delivery crosses the bounded post and the drain, and the line is said by a
//!   running LSL script on a part the store would not have subscribed before
//!   this item.
//! - **An avatar is the collider**
//!   (`a_static_scripted_part_is_told_of_an_avatar_that_lands_on_it`), the
//!   review's second case, over the rig `avatar_collision.rs` places an arrival
//!   above. The pin's `CreateDetObject(ScenePresence)` (2864-2884) takes the
//!   key from `av.UUID` at 2869 and the part's from `obj.UUID` at 2852, so the
//!   two cases expect a key from two different builders and the avatar's is the
//!   one `collision_raise_replay.rs` records the oracle cannot reach.
//!
//! The two worker tests are the slow ones and both are paced rather than
//! budgeted: `[Jolt] PhysicsStepRate = 0` makes one heartbeat exactly one
//! backend step (`collision_detect.rs`'s `cd_falling_box` holds that bargain),
//! and the frame loop paces one pass per `FRAME_TIME` of 90.9 ms, so the drop
//! stands 99 m above the door and covers it in about fifty passes — four and a
//! half seconds of real time — while the start's drive publishes the word
//! before it answers and the refresh takes one pass. The margin is a factor of
//! twenty, and the test says where it waits so a rig that stopped placing this
//! part reddens on the line and not on a silence that looks like the FIX.

use super::*;
use crate::frame::character::{PoseOwner, region_extent};
// The refresh half of `hand_to_physics`, named on its own because one case below
// has to publish between the two calls `hand_to_physics` makes in this order and
// so cannot run them as one.
use crate::frame::scene_contact_subscription::refresh_contact_subscriptions;
// The schedule the four cases at the foot of this file read on its own, for a
// pass raises its marks and spends them in the same call and a case cannot read
// either out of a handoff (`cs_scheduled` below).
use crate::frame::run::schedule_uncertain_roots;
use ferroan_scripting::{
    RanEvent, RegionNote, ScriptThread, SessionId, SharedRuntime, StartRouting,
};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Instant;

/// The longest a worker test waits for a line, as the three collision replays
/// beside this one wait.
const CS_WAIT: Duration = Duration::from_secs(60);

/// The quiet window after the first line. A resting contact makes the worker
/// report the pair again once the body wakes, so the window holds whatever
/// arrives to the one line the rig asked for and does not claim only one
/// arrives.
const CS_QUIET: Duration = Duration::from_secs(2);

/// The drop's own ini: Jolt, one backend step per heartbeat, the phlox section
/// the other physics rigs carry.
const CS_INI: &str = "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The uuids of the parts these rigs place, in one block of their own so no
/// other test in the crate can name them by accident.
const CS_DOOR_UUID: u128 = 0x932_B001;
const CS_DROP_UUID: u128 = 0x932_B002;
const CS_PLAIN_UUID: u128 = 0x932_B003;
const CS_NEEDED_UUID: u128 = 0x932_B004;
const CS_LAND_UUID: u128 = 0x932_B005;
const CS_PHANTOM_LAND_UUID: u128 = 0x932_B006;
const CS_PHANTOM_OBJECT_UUID: u128 = 0x932_B007;
const CS_SENSOR_START_UUID: u128 = 0x932_B008;
const CS_SENSOR_LAND_UUID: u128 = 0x932_B009;
const CS_LINK_ROOT_UUID: u128 = 0x932_B00A;
const CS_LINK_CHILD_UUID: u128 = 0x932_B00B;
const CS_AVATAR_UUID: u128 = 0x932_B00C;
/// The part that falls away from its stored pose while its gate is still down,
/// so the flip has a pose to preserve.
const CS_PHYS_UUID: u128 = 0x932_B00D;
const CS_OWNER: u128 = 0x932_B0F0;
const CS_ITEM_BASE: u128 = 0x932_B100;

/// `SlConst.PERMISSION_CHANGE_LINKS` (`SlConst.cs` 212 at Pin10 `7dbaf74dd6`),
/// the bit a script item's grant has to carry for `llBreakLink` to run, and the
/// figure `frame.rs`'s own private `PERM_CHANGE_LINKS` holds for the same bit.
/// Named here as well as there because [`cs_part`] installs it on the row and
/// the gate below reads it off the store, not off a constant in the module under
/// test: the recording's `break-child` section carries this grant and nothing
/// else (`fixtures/script-oracle/link-unlink.txt`, read out at
/// `link_unlink_replay.rs`'s `lu_grant`), and `lu_grant` names it a third time.
const CS_CHANGE_LINKS: i32 = 128;

/// The door's and the platform's place: a one-metre cube, static, scripted.
const CS_DOOR_AT: [f32; 3] = [128.0, 128.0, 40.0];

/// The drop's place, directly above the door. Its lower face stands 99 m above
/// the door's upper face, which at one step per 90.9 ms pass is about fifty
/// passes of fall.
const CS_DROP_AT: [f32; 3] = [128.0, 128.0, 140.0];

/// The platform the avatar lands on, as `avatar_collision.rs`'s rig places it:
/// full extents 10 × 10 × 0.3 m centred 0.15 m over the terrain, so its top is
/// 0.3 m above it and an arrival 3 m up covers the gap in a handful of frames.
const CS_PLATFORM: ([f32; 3], [f32; 3]) = ([5.0, 5.0, 0.15], [104.0, 128.0, 25.15]);

/// The terrain every cell of that region carries, as `avatar_collision.rs`'s
/// rig lays it, so the only two supports an avatar finds are the terrain and
/// the platform.
const CS_TERRAIN: f32 = 25.0;

/// The frames the avatar's fall is given, as `avatar_collision.rs`'s `SETTLE`
/// gives them: the arrival is 3 m above its support and covers the gap in a
/// handful of frames, and the budget is what a stalled worker costs before the
/// test says so rather than before the run ends.
const CS_SETTLE: u32 = 240;

/// The falling part's own place and pacing, as `cd_falling_box` in
/// `collision_detect.rs` gives its box: one metre of box 40 m over a terrain at
/// 0, stepped `CS_PHYS_BEATS` times at 1/11 s. Twelve of them cover about
/// 5.8 m of free fall under the region's -9.80665 (`jolt_config.rs` 185), which
/// is inside the window the case below demands and far short of the terrain.
const CS_PHYS_AT: [f32; 3] = [128.0, 128.0, 40.0];
const CS_PHYS_GROUND: f32 = 0.0;
const CS_PHYS_BEATS: u32 = 12;

/// How far the body must have fallen before the flip, the margin
/// `a_falling_collider_reports_its_actors_position_and_velocity` gives its own
/// drop. A rig whose body never left its stored pose would prove nothing, so the
/// case asserts this before it asserts the flip.
const CS_DIVERGED: f32 = 1.0;

/// The buoyancy `llSetBuoyancy` writes in the combined-change rig, the review's
/// own figure. The rig lays no water plane, so the value changes the descriptor
/// and not the trajectory, which is what makes the pose pair below a witness of
/// the route and not of the physics.
const CS_BUOYANCY: f32 = 0.25;

/// The chunking rig's ini: [`CS_INI`] and `[Jolt] MaxBodies = 4`, the figure the
/// review's second case names. Three box slots then, the terrain holding one,
/// against four changed parts — and parts and slots are different numbers for a
/// linkset, which is the whole of Q932 review FIX 2.
const CS_WELD_INI: &str = "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\nMaxBodies = 4\n";

/// The stopped-worker rig's ini: [`CS_WELD_INI`] with one more body. Its four
/// parts are unwelded and each takes a slot, so four parts and the terrain's body
/// are five and `MaxBodies = 5` is what places all four; the rig's witness is the
/// frame's record and not a batch, and the batch it sends — four entries against
/// four slots — is one a live worker would admit and a gone one refuses.
const CS_TIGHT_INI: &str =
    "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\nMaxBodies = 5\n";

/// The falling pair's place in the chunking rig: a two-part welded linkset whose
/// lower face is 1.5 m over the struck pair's upper face. The measure is exact
/// and not a guess — `cs_part`'s profile curve 1 and path curve 16 are
/// `PROFILE_SQUARE` and `PATH_STRAIGHT` (`analytic.rs` 59 and 63), which cook to
/// `AnalyticShape::Box` with 0.5 m half-extents at `size = [1, 1, 1]`
/// (`analytic.rs` 111-115), so the struck pair spans 0 to 1 m and this one 2.5 to
/// 3.5 m. Bodies placed touching would report a contact whether or not the worker
/// was ever told to, which is the one thing this rig cannot allow.
const CS_FALL_AT: [f32; 3] = [128.0, 128.0, 3.0];

/// The struck pair's place: the review's two solos, each resting on the terrain
/// at [`CS_PHYS_GROUND`] and side by side under the faller's two halves, at
/// x = 128 and x = 129 against the faller's root at 128 and its child's offset of
/// one metre along x.
const CS_ANVIL_A_AT: [f32; 3] = [128.0, 128.0, 0.5];
const CS_ANVIL_B_AT: [f32; 3] = [129.0, 128.0, 0.5];

/// The chunking rig's backend step, and why it is not the other rigs' 1/11 s.
/// 1.5 m of fall under the region's -9.80665 takes 0.55 s and arrives at 5.43 m/s,
/// so a 1/60 s step carries 0.090 m into the step against a 1 m thick struck box
/// and the contact cannot tunnel through it. A 1/11 s step carries 0.49 m and the
/// same contact is a matter of the solver's tolerance rather than of the
/// subscription.
const CS_CHUNK_STEP: f64 = 1.0 / 60.0;

/// The beats the chunking rig gives the faller, and the window it gives beside
/// them. The fall is about 33 beats at [`CS_CHUNK_STEP`], so the budget is two
/// seconds of simulation and is what a rig that stopped reporting a contact costs
/// before the case says so rather than before the run ends; [`CS_WAIT`] is the
/// other half of that and is the same sixty seconds the two script rigs wait.
const CS_CHUNK_BEATS: u32 = 120;

/// The chunking and stopped-worker rigs' uuids, in one block beside the others so
/// no other test in the crate can name them by accident: the falling welded pair,
/// the two struck solos, and the four-part linkset the stopped-worker rig places.
const CS_FALL_ROOT_UUID: u128 = 0x932_B00E;
const CS_FALL_CHILD_UUID: u128 = 0x932_B00F;
const CS_ANVIL_A_UUID: u128 = 0x932_B010;
const CS_ANVIL_B_UUID: u128 = 0x932_B011;
const CS_TIGHT_ROOT_UUID: u128 = 0x932_B012;
const CS_TIGHT_CHILD_UUID: u128 = 0x932_B013;
const CS_TIGHT_THIRD_UUID: u128 = 0x932_B014;
const CS_TIGHT_FOURTH_UUID: u128 = 0x932_B015;

/// The partial-application rig's three parts, in one block beside the others for
/// the same reason: the part whose gate the review measured as lost, the part the
/// frame's record claims and the worker never held, and the part that falls onto
/// the first. The dropper is created first and placed last, so the two roots the
/// gate pass carries are the two with the higher locals and their two entries are
/// one chunk against the bound's three.
const CS_DROPPED_UUID: u128 = 0x932_B016;
const CS_STUCK_UUID: u128 = 0x932_B017;
const CS_UNHELD_UUID: u128 = 0x932_B018;

/// The struck part's place in the partial-application rig: [`CS_ANVIL_A_AT`'s own
/// figure, directly under the dropper, so the two share the chunking rig's
/// geometry and its 1.5 m of fall. Its own name because the rig places one struck
/// part and not the chunking rig's pair, and a constant whose doc names another
/// test's shape would read as a shared rig that is not one.
const CS_STUCK_AT: [f32; 3] = [128.0, 128.0, 0.5];

/// The unheld part's place. It is never placed — that is what the case is about —
/// so the figure only has to be somewhere a part could stand, and it is the
/// chunking rig's second anvil's so the two rigs read alike.
const CS_UNHELD_AT: [f32; 3] = [129.0, 128.0, 0.5];

/// The part the two refused-replacement cases below turn and leave, and its uuid.
///
/// A uuid of its own and not [`CS_STUCK_UUID`]'s, so the three rigs that carry a
/// struck part read alike and no two of them share one: [`cs_item`] derives an
/// item's uuid from a part's own, and a part that shares a uuid with another's
/// shares the item too. Its place is [`CS_STUCK_AT`]'s in the first of the two,
/// where the dropper falls straight down onto it exactly as the partial-application
/// rig's falls onto the struck part, and the figure only has to be somewhere a part
/// could stand in the second, where nothing falls.
const CS_TURNED_UUID: u128 = 0x932_B019;

/// The two linksets the two cases below carry, a pair of uuids to each.
///
/// A pair per rig and not one shared, for the reason [`CS_TURNED_UUID`]'s own doc
/// gives: [`cs_item`] derives an item's uuid from a part's own, so two parts that
/// share a uuid share the item too, and the item is what a rig publishes to. The
/// first rig publishes to one part and gives the other none, which is why its pair
/// has to differ from every other rig's; the second carries no script at all, and
/// its two are here for the same reason read the other way -- a part that shares a
/// uuid with another rig's shares the item that rig publishes to.
const CS_MOVED_UUID: u128 = 0x932_B01A;
const CS_STOOD_UUID: u128 = 0x932_B01B;
const CS_SHORT_ROOT_UUID: u128 = 0x932_B01C;
const CS_SHORT_CHILD_UUID: u128 = 0x932_B01D;

/// The review's detached-child rig's three parts, in one block beside the others
/// for the reason [`CS_TURNED_UUID`]'s own doc gives: [`cs_item`] derives an item's
/// uuid from a part's own, so two parts that share a uuid share the item too, and
/// this rig publishes to one part and grants a delink from the other. The root is
/// the part the script breaks link 2 from and the child the one that becomes its own
/// root; the faller is the prim that lands on the child once its gate is back.
const CS_DETACHED_ROOT_UUID: u128 = 0x932_B01E;
const CS_DETACHED_CHILD_UUID: u128 = 0x932_B01F;
const CS_DETACHED_FALLER_UUID: u128 = 0x932_B020;

/// The child's place after the delink, and the faller's over it.
///
/// [`cs_weld`] puts the root at the group's place and steps each member one metre
/// along x, so the child stands at x = 129 against the root's 128, and
/// `delink_part` (`link.rs` 892-897) writes that world position into the child's
/// `group_position` and zeroes its offset, so the delink leaves it at 129 and not
/// back at the root's.
/// The faller is [`CS_FALL_AT`]'s own figure moved one metre along x to stand over
/// the child rather than over the root: the same 1.5 m of gap between the two
/// boxes' faces, which is the gap the review measured ("A falling prim settled on
/// it at 1.5 m"), and the same 1/60 s step that carries 0.090 m into a step against
/// a 1 m thick struck box.
const CS_DETACHED_FALL_AT: [f32; 3] = [129.0, 128.0, 3.0];

/// The root the linked-child case links the reviewed pair into, and its place.
///
/// A solo of its own and not a third member of the reviewed linkset: `link_objects`
/// resolves a listed part to **its** root and collects that root's whole group
/// (`frame.rs` 42506-42513), so the pair crosses whole and the child's owner
/// changes from the reviewed root to this one, which is the change the schedule
/// reads and the one a list written at the refusal cannot see.
///
/// Four metres along x from [`CS_STUCK_AT`] and not the reviewed pair's one, so
/// no two boxes' faces touch: the chunking rig's own note is that bodies placed
/// touching report a contact whether or not the worker was ever told to, and a
/// merged group of three is the one shape here where two bodies could come to
/// rest against each other.
const CS_LINKED_INTO_UUID: u128 = 0x932_B021;
const CS_LINKED_INTO_AT: [f32; 3] = [132.0, 128.0, 0.5];

/// The counted case's two-part linkset: a root and a child, both scripted, both
/// carrying the word, so one refused batch leaves **two** locals under **one**
/// root and the mark the case counts is one and not two. Its own pair of uuids
/// for the reason [`CS_TURNED_UUID`]'s doc gives, and no faller with it: nothing
/// falls in this case and the witness is the count.
const CS_COUNTED_ROOT_UUID: u128 = 0x932_B022;
const CS_COUNTED_CHILD_UUID: u128 = 0x932_B023;

/// The local the full-queue rig's fill sits on: one the region holds no part for,
/// so `sit_part` answers `None` and every queued job is a query that reports a
/// miss. The rig fills the worker's request queue and nothing else, and a fill
/// that dispatched at a real part would move the bodies the delivery below reads.
const CS_SIT_LOCAL: u32 = u32::MAX;

/// One engine event's bit of a subscription word, spelled the way
/// [`ferroan_scripting::SharedRuntime::ANYTOUCH`] spells the touch trio: the
/// engine event index less one. Built here and not read from the production
/// module's own masks, so a wrong mask in there reddens a row of the table
/// below and not a comparison of the code with itself.
const fn cs_bit(event: ObjectEvent) -> u64 {
    1u64 << (event.index() as u64 - 1)
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// One stored part: a one-metre cube at `at`, with the `Physics` bit when
/// `physical`, the group's phantom bit when `phantom`, the volume-detect flag
/// when `detect`, and one running LSL item when `item` is set.
///
/// The shape lines are `box_group`'s in `frame.rs`, the motion lines are
/// `cd_falling_box`'s in `collision_detect.rs` and the item row is `cr_part`'s
/// in `collision_raise_replay.rs`; together they are what makes the store admit
/// a part the worker will place and the route will find a script for.
/// `restitution` is zero and not `blank_part`'s 0.5 so a drop lands and stays:
/// the first `collision_start` is the witness either way, and a bounce would
/// add a second one the quiet window then has to argue about.
fn cs_part(
    uuid: u128,
    at: [f32; 3],
    physical: bool,
    phantom: bool,
    detect: bool,
    item: Option<Uuid>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.name = "Part".to_owned();
    part.owner_id = Uuid::from_u128(CS_OWNER);
    // A stored part carries its two masks off its own row (`objects.rs` 1028,
    // written back out at `xml.rs` 443) and `blank_part()` leaves both at zero
    // (`xml_read.rs` 1049), so the parts install the pair a rezzed root carries
    // (`script_rez.rs` 1867) and `forced_link_refusals.rs` 96-104 installs the
    // first of for the same reason. Both are read where a case below commits a
    // group: `LinksetPermissions::from_parts` clamps the committed part's
    // effective owner mask by `(root.base_mask & PERM_ALL_EFFECTIVE) |
    // PERM_MOVE` (`client_flags.rs` 137), and the owner's mask is what
    // `unlocked` is (`client_flags.rs` 183) and therefore what the viewer's link
    // and delink posts read `PERM_MODIFY` off. No case above them commits a
    // group or asks a permission question, so neither line moves a gate.
    part.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    part.owner_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    part.group_position = at;
    part.offset = [0.0; 3];
    part.rotation = [0.0, 0.0, 0.0, 1.0];
    part.link_num = 1;
    part.velocity = [0.0; 3];
    part.restitution = 0.0;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.shape.profile_curve = 1;
    part.shape.path_curve = 16;
    part.shape.path_scale_x = 100;
    part.shape.path_scale_y = 100;
    part.volume_detect = detect;
    if detect {
        // The bit and the field together, as `prim_flags::set_volume_detect`
        // (574-580) writes them and as every route the region has derives them:
        // the three SQL row readers write both too — SQLite's at `objects.rs`
        // 1171-1175 and 1268, MySQL's at 2081 and 2201, PostgreSQL's at 2868
        // and 2962 — and both OAR arms at `xml_read.rs` 403-407 and 429-436 do
        // the same. A rig that set the field alone would build a part no
        // production writer produces, and the pin's own `VolumeDetectActive`
        // getter (`SceneObjectPart.cs` 310-318) reads the bit and nothing else,
        // which is also what `scene_collision_raise`'s 3108 gate reads.
        part.flags |= crate::prim_flags::VOLUME_DETECT;
    }
    if physical {
        part.flags |= crate::prim_flags::PHYSICS;
    }
    if phantom {
        part.flags |= crate::prim_flags::PHANTOM;
    }
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = item;
        row.inv_type = INV_TYPE_LSL;
        // The asset-type column and not the inventory-type one, as `cr_part`'s
        // note says: `script_item_ids` reads `AssetType.LSLText`, and a row
        // that carries only the inventory type is invisible to the route's item
        // list and to the mask read alike.
        row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        row.running = true;
        // The owner's grant on the row, which is the pair `part_item_grant`
        // answers and nothing else reads (`stored_scene.rs` 6340-6358), and the
        // figure the recording's own `break-child` and `break-all` sections
        // carry (`fixtures/script-oracle/link-unlink.txt`, read out at
        // `link_unlink_replay.rs`'s `lu_grant`): the owner as granter and
        // `SlConst.PERMISSION_CHANGE_LINKS` as the mask. `blank_item` leaves the
        // mask at zero, which is the fresh item the three no-permission sections
        // of that recording run over, and the script delink path's gate answers
        // it with the pin's own shout.
        row.perms_granter = Uuid::from_u128(CS_OWNER);
        row.perms_mask = CS_CHANGE_LINKS;
        part.items.push(row);
    }
    part
}

fn cs_group(parts: Vec<ObjectPart>) -> crate::ObjectGroup {
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// The item a part's script rides, derived from the part's own uuid so no two
/// parts of a rig share one and none collides with another test's.
fn cs_item(uuid: u128) -> Uuid {
    Uuid::from_u128(CS_ITEM_BASE + (uuid & 0xFF))
}

/// `llSetBuoyancy`'s call, as `move_hover_buoyancy.rs`'s own rig builds it: a
/// local owner on the root, the float in the first slot. Driven through
/// [`Scene::scene_call`] and not through the store's setter, because the point
/// of the combined-change case below is that the handler writes the stored
/// overlay **and** the live actor and the record the part was placed with stays
/// where it was — which is the handler's doing and not a test's.
fn cs_buoyancy_call(root: u32, value: f32) -> SceneCall {
    SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_SET_BUOYANCY,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs {
            floats: vec![value],
            ..Default::default()
        },
    }
}

/// `llBreakLink(linknum)`'s call, as the review's reproduction drives it: the
/// group's own script breaking one of its children.
///
/// Driven through [`Scene::scene_call`] and not through the store for the same
/// reason [`cs_buoyancy_call`] is, and the three fields the gate reads are the
/// route's own at `frame.rs` 32420-32447: the owner resolves to the part the call
/// comes from, the item is the row whose grant `part_item_grant` answers, and the
/// link number names the child. The number is the pin's and not a guess —
/// `LINK_ROOT` is 1 and `LINK_THIS` -4 (`frame.rs` 1322-1326 over
/// `SlConst.cs` 134-138), so 2 is the second member, which is what
/// `forced_link_refusals.rs`'s `break-child` control passes for the same call and
/// what makes `scene_break_link` resolve a child rather than refuse the root at
/// 32478-32481.
///
/// The grant has to carry [`CS_CHANGE_LINKS`] or the route answers the mask gate's
/// shout instead of running (`frame.rs` 32436-32443), which is the same refusal
/// `forced_link_refusals.rs`'s control records over a fresh item, and `cs_part`
/// installs it on every item it builds for that reason.
fn cs_break_link_call(root: u32, item: Uuid, linknum: i32) -> SceneCall {
    SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_BREAK_LINK,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: SessionId::Item(Uuid::nil()),
        item: Some(item),
        args: ferroan_scripting::SceneArgs {
            ints: vec![linknum],
            ..Default::default()
        },
    }
}

/// A welded linkset: `uuids` one-metre cubes in a row along x, the first the
/// root and the rest its children, each a metre further along than the one
/// before it, so the compound is a row and not a stack.
///
/// The store overwrites `parent_id` — index 0 is the root and every other
/// member takes the root's local id (`stored_scene.rs` 3419-3428) — so what
/// makes a member a child here is its place after the first and its `offset`,
/// which is the cut table's linkset row's own shape. `link_num` is the pin's
/// numbering, the root 1 and each member one more, and `link_order` sorts on it
/// (`stored_scene.rs` 3401).
///
/// `physical` is the bit every member carries, which is what
/// `ApplyPhysicsToParts` hands a linkset (`SceneObjectGroup.cs` 3163-3178 at
/// Pin10 `7dbaf74dd6`) and what the store reads off the root
/// (`stored_scene.rs` 3390-3394). `items` is one script per member or `None`,
/// and a rig gives the root's alone: 5425-5429's merge carries a root's word to
/// every member, which is what makes one published word move four gates. It is
/// indexed by member, so a slice shorter than `uuids` panics here rather than
/// building a part with no script — a test helper's contract and not a bound.
///
/// **A one-element `uuids` is a solo and not a linkset**, and the two rigs that
/// use this helper for a solo mean it: the struck pair in
/// [`four_gates_over_three_body_slots_reach_the_worker_as_chunks`] is two calls
/// of one part each, because a solo's actor is its own local and a contact the
/// worker reports therefore names a part the rig placed by name. Only `physical`
/// members weld, so a static call here builds one static body and no compound.
fn cs_weld(
    uuids: &[u128],
    at: [f32; 3],
    physical: bool,
    items: &[Option<Uuid>],
) -> crate::ObjectGroup {
    let mut parts = Vec::new();
    for (index, uuid) in uuids.iter().enumerate() {
        let mut part = cs_part(*uuid, at, physical, false, false, items[index]);
        part.link_num = index as i32 + 1;
        // A child's offset is from the root and not from its neighbour, so the
        // root stays at the group's own place and each member steps one metre
        // along x. `cs_part` leaves it at the origin for the root's sake.
        part.offset = [index as f32, 0.0, 0.0];
        // The soundless physical part, as the falling rig above gives it: a part
        // that holds a collision sound is subscribed by 5439's **first**
        // disjunct at placement, and a rig whose gates rise on its own would
        // witness nothing about the pass below.
        part.collision_sound_type = crate::collision_sounds::collision_sound_type(
            crate::collision_sounds::INVALID_COLLISION_SOUND,
        );
        parts.push(part);
    }
    cs_group(parts)
}

/// The struck part's script: one handler, one line. `collision_start` and
/// nothing else, so the first contact is the whole of what the rig can say and
/// a resting contact the worker reports again says the same line again rather
/// than a different one.
///
/// Three of the four fields on that line are witnesses and none of them is a
/// number decoded from the rig's own input. The key is `llDetectedKey(0)`,
/// which the pin fills from `obj.UUID` for a part collider
/// (`SceneObjectPart.cs` 2852 at Pin10) and from `av.UUID` for a presence
/// (2869), so each worker test expects the uuid its own rig placed.
///
/// `placed_z` adds the review's second NIT and the Q928 review's standing ask,
/// and only where the rig can carry it. `CreateDetObject`'s three motion getters
/// read the actor live for a **part** — 882 for `AbsolutePosition`, 1055 for
/// `Velocity`, the second gated on `IsPhysical` — and fall back to the stored
/// field only when the actor is absent; `det_object_part` (284-322) is that
/// branch, and `Scene::actor_states` is the batched worker read that puts the
/// figures there, which `a_falling_collider_reports_its_actors_position_and_velocity`
/// in `collision_detect.rs` already holds against a store-built record. A record
/// built over the store would carry the pose and the zero velocity the rig
/// placed, so the script says `stored` twice where the pin says the actor's
/// figures and `actor` twice where it does not: `placed_z` is the collider's own
/// placed height, and the threshold is that less a metre, which no body that has
/// begun to fall is still above; the velocity half needs no figure at all
/// because the rig places every collider at rest and gravity is the only motion
/// it has. A rig that read the store reddens on the two words and not on a
/// tolerance.
///
/// `None` leaves the two fields off, which is what the avatar's rig takes. The
/// presence branch does not go through `actor_states`: `det_object_avatar` reads
/// `avatar.pose`, the frame's own mirror of the presence and not the worker's
/// readout, so the same two words would witness a different question from the
/// one this rig is placed to ask and would say nothing about the read Q928's
/// first finding was about.
/// The empty `state_entry` is not decoration. `collision_raise_replay.rs`'s
/// `CR_SCRIPT_HEAD` carries one for the same reason and the avatar test asserts
/// on it: `RegionStart::ran_state_entry` is the executor's own report that the
/// state entry ran, and a script with no such handler answers `false` however
/// well the rest of it works, which would turn "the platform never started" into
/// "the platform said nothing" at the far end of a sixty-second wait.
fn cs_script(tag: &str, placed_z: Option<f32>) -> String {
    let body = match placed_z {
        Some(z) => format!(
            "        vector p = llDetectedPos(0);\n        vector v = llDetectedVel(0);\n        \
             string from = \"stored\";\n        if (p.z < {:.1}) from = \"actor\";\n        \
             string motion = \"stored\";\n        if (v.z < 0.0) motion = \"actor\";\n        \
             llSay(0, \"{tag} \" + (string)n + \" key \" + (string)llDetectedKey(0) + \" \" + \
             from + \" \" + motion);\n",
            z - 1.0
        ),
        None => format!(
            "        llSay(0, \"{tag} \" + (string)n + \" key \" + \
             (string)llDetectedKey(0));\n"
        ),
    };
    format!(
        "default\n{{\n    state_entry()\n    {{\n    }}\n    collision_start(integer n)\n    \
         {{\n{body}    }}\n}}\n"
    )
}

/// What the sink was handed: every say in order, and the state entries that
/// completed beside them.
#[derive(Default)]
struct CsSink {
    says: Vec<String>,
    settled: usize,
}

fn cs_note(note: RegionNote, what: &str, got: &mut CsSink) {
    match note {
        RegionNote::Says(says) => {
            for say in says {
                assert_eq!(
                    say.channel, 0,
                    "the {what} run said on channel {}",
                    say.channel
                );
                got.says
                    .push(String::from_utf8_lossy(&say.message).into_owned());
            }
        }
        RegionNote::Ran(events) => {
            got.settled += events
                .iter()
                .filter(|(event, completed)| *completed && *event == RanEvent::StateEntry)
                .count();
        }
        RegionNote::Fault(text) => panic!("the {what} run faulted: {text}"),
        RegionNote::Killed { message } => panic!("the {what} run was killed: {message}"),
    }
}

/// Every note on `rx` until the rig has one say, then [`CS_QUIET`] of quiet.
///
/// The two halves are separate because they prove separate things. The first
/// has a deadline of its own and names what it was waiting for, so a rig whose
/// gate never rose fails here in words rather than as an empty vector. The
/// second reads whatever the worker reports of a contact that is still there
/// and holds it to the one line the rig asked for.
fn cs_first_line(rx: &mpsc::Receiver<RegionNote>, what: &str, mut got: CsSink) -> CsSink {
    let deadline = Instant::now() + CS_WAIT;
    while got.says.is_empty() {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "{what}: the part said nothing within {CS_WAIT:?}; the run completed {} state \
             entries and said {:?}",
            got.settled,
            got.says
        );
        match rx.recv_timeout(left.min(Duration::from_millis(250))) {
            Ok(note) => cs_note(note, what, &mut got),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{what}'s sink closed"),
        }
    }
    loop {
        match rx.recv_timeout(CS_QUIET) {
            Ok(note) => {
                let before = got.says.len();
                cs_note(note, what, &mut got);
                for line in &got.says[before..] {
                    assert_eq!(
                        line, &got.says[0],
                        "{what}: a line the rig did not ask for: {line:?}, after {:?}",
                        got.says[0]
                    );
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{what}'s sink closed"),
        }
    }
    got
}

// ── The cut table ────────────────────────────────────────────────────────────

/// The pin's 5425-5437 over nine parts, and the gate each one earns.
///
/// The nine are the three kinds, the merge between them, and the two answers a
/// part with no script at all has. Row one is the pre-FIX answer: a part with
/// no script and no collision sound is not subscribed, which is what the store's
/// `hassound` alone says and what the review's "a scripted prim that is not
/// physical is never told" is about. Rows two and three are the needed cut's two
/// arms — an object bit and a land bit both subscribe a part that is neither a
/// detector nor phantom, which is why the mask carries all six bits and not the
/// three a reader might expect. Rows four to seven are the two cuts that take
/// bits away: a phantom part is cut to the three land bits, so its object
/// handlers subscribe nothing and its land handlers subscribe it, and a volume
/// detector is cut to the two object bits, so the reverse holds. Rows eight and
/// nine are 5425-5429's merge over a linkset whose root holds the script and
/// whose child holds none: both are subscribed by the root's word alone, which
/// is the case a per-part read without the root answers `false` for.
///
/// The seven static rows and the two phantom rows are built differently, and
/// both differences are the pin's and not the table's. A phantom part that is
/// neither physical nor a detector is handed no actor at 2357-2360 and returns
/// at 5417-5419, so the two phantom rows are physical; and a physical part that
/// holds a collision sound is subscribed by 5439's first disjunct whatever the
/// cut says, so those two carry the pin's invalid sound key and no other. Every
/// row's earned gate is therefore the cut's own answer and not `hassound`'s,
/// except row one, which is `hassound`'s absence and the pre-FIX answer.
#[test]
fn the_three_masks_cut_the_subscription_by_the_kind_of_part() {
    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();

    // One row: the part's uuid, the word its script publishes (zero for a part
    // with no script), the gate the pin's cut earns and what the row is for.
    let mut rows: Vec<(u128, u64, bool, &'static str)> = Vec::new();
    let publish = |uuid: u128,
                   word: u64,
                   rows: &mut Vec<(u128, u64, bool, &'static str)>,
                   want: bool,
                   why: &'static str| {
        if word != 0 {
            runtime.mark(SessionId::Item(cs_item(uuid)), 0);
            runtime.publish_subscription(SessionId::Item(cs_item(uuid)), word);
        }
        rows.push((uuid, word, want, why));
    };

    // A part with no script and no collision sound.
    publish(
        CS_PLAIN_UUID,
        0,
        &mut rows,
        false,
        "no script and no collision sound: the store's `hassound` alone, which is \
         the first disjunct of SceneObjectPart.cs 5439",
    );
    // The needed cut, object arm.
    publish(
        CS_NEEDED_UUID,
        cs_bit(ObjectEvent::CollisionStart),
        &mut rows,
        true,
        "collision_start under PhysicsNeededSubsEvents (5437's else arm)",
    );
    // The needed cut, land arm.
    publish(
        CS_LAND_UUID,
        cs_bit(ObjectEvent::LandCollision),
        &mut rows,
        true,
        "land_collision under PhysicsNeededSubsEvents, the third of its six bits",
    );
    // The phantom cut keeps the land bits.
    publish(
        CS_PHANTOM_LAND_UUID,
        cs_bit(ObjectEvent::LandCollision),
        &mut rows,
        true,
        "land_collision under PhyscicsPhantonSubsEvents (5435)",
    );
    // The phantom cut takes the object bits away.
    publish(
        CS_PHANTOM_OBJECT_UUID,
        cs_bit(ObjectEvent::CollisionStart),
        &mut rows,
        false,
        "collision_start under PhyscicsPhantonSubsEvents, which carries no object bit",
    );
    // The detector cut keeps the two object bits.
    publish(
        CS_SENSOR_START_UUID,
        cs_bit(ObjectEvent::CollisionStart),
        &mut rows,
        true,
        "collision_start under PhyscicsVolumeDtcSubsEvents (5433)",
    );
    // The detector cut takes the land bits away.
    publish(
        CS_SENSOR_LAND_UUID,
        cs_bit(ObjectEvent::LandCollision),
        &mut rows,
        false,
        "land_collision under PhyscicsVolumeDtcSubsEvents, which carries no land bit",
    );
    // The merge: the root holds the script and the child holds none.
    publish(
        CS_LINK_ROOT_UUID,
        cs_bit(ObjectEvent::CollisionStart),
        &mut rows,
        true,
        "collision_start on a linkset root, whose child merges with it (5425-5429)",
    );

    let mut groups: Vec<crate::ObjectGroup> = Vec::new();
    for (uuid, word, _, _) in &rows {
        // The descriptor reads `phantom` off the root's flags and `sensor` off
        // the part's own, so both kinds are set here and nowhere else.
        let phantom = *uuid == CS_PHANTOM_LAND_UUID || *uuid == CS_PHANTOM_OBJECT_UUID;
        let detect = *uuid == CS_SENSOR_START_UUID || *uuid == CS_SENSOR_LAND_UUID;
        let mut part = cs_part(
            *uuid,
            CS_DOOR_AT,
            // The two phantom rows are physical and the other seven are not, and
            // the reason is the pin's own admission at 2350-2366 rather than
            // anything the cut decides: `(!isPhantom || isPhysical ||
            // _VolumeDetectActive)` hands no actor to a phantom part that is
            // neither physical nor a detector, and 5417-5419 returns on a null
            // `PhysActor` before 5432-5437 is ever reached. A phantom row built
            // static would therefore witness the admission and say nothing about
            // the mask, which is what made the first run of this table redden
            // with "the descriptor list holds no part for 0x932b006". The
            // detector rows need no such help: `_VolumeDetectActive` forces
            // `isPhantom` at 2354-2355 and then admits the part anyway.
            phantom,
            phantom,
            detect,
            (*word != 0).then(|| cs_item(*uuid)),
        );
        if phantom {
            // A physical part that holds a collision sound is subscribed by
            // 5439's **first** disjunct whatever the cut says, so the row would
            // pass on `hassound` and witness nothing about 5434-5435. The pin's
            // own route to a soundless physical part is `CollisionSoundType < 0`
            // — `invalidCollisionSoundUUID` (1666) through the setter at
            // 1702-1707, and Q504's `PRIM_COLLISION_SOUND` write reaches it here
            // — and the review of this row names it as the second way a part
            // loses its events. Derived from the constant and not written as a
            // literal, so the row and the crate's own sentinel cannot drift.
            part.collision_sound_type = crate::collision_sounds::collision_sound_type(
                crate::collision_sounds::INVALID_COLLISION_SOUND,
            );
        }
        if *uuid == CS_LINK_ROOT_UUID {
            let mut child = cs_part(CS_LINK_CHILD_UUID, CS_DOOR_AT, false, false, false, None);
            child.parent_id = 1;
            child.offset = [0.5, 0.0, 0.0];
            groups.push(cs_group(vec![part, child]));
        } else {
            groups.push(cs_group(vec![part]));
        }
    }

    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.script_runtime = Some(Arc::clone(&runtime));

    for (uuid, _word, wanted, why) in &rows {
        let root = scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(*uuid))
            .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"));
        let mut prims = scene.objects.physics_prims(root);
        scene.apply_contact_subscription(&mut prims);
        let earned = prims
            .iter()
            .find(|prim| prim.local == root)
            .unwrap_or_else(|| panic!("the descriptor list holds no part for {uuid:#x}"))
            .wants_contact_events;
        assert_eq!(
            earned, *wanted,
            "{why} ({uuid:#x}): the gate the pin's 5432-5437 cut earns"
        );
    }

    // The merge over the child: the same call carries one root's parts, so the
    // child's gate is the root's word cut by the child's own kind.
    let child = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_LINK_CHILD_UUID))
        .expect("the linkset's child admits");
    let root = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_LINK_ROOT_UUID))
        .expect("the linkset's root admits");
    let mut prims = scene.objects.physics_prims(root);
    scene.apply_contact_subscription(&mut prims);
    let earned = prims
        .iter()
        .find(|prim| prim.local == child)
        .expect("the descriptor list holds the child")
        .wants_contact_events;
    assert!(
        earned,
        "a child that holds no script is subscribed by its root's word alone \
         (SceneObjectPart.cs 5425-5429 at Pin10 7dbaf74dd6)"
    );
}

// ── The gate ─────────────────────────────────────────────────────────────────

/// The gate the worker's prims are diffed against, read off the record the
/// frame keeps: `Scene::physics_placed` is the sync's own output and the
/// dispatch's `is_subscribed_prim` reads the worker's copy of the same figures.
fn cs_gate(scene: &Scene, root: u32) -> bool {
    let placed = scene
        .physics_placed
        .get(&root)
        .unwrap_or_else(|| panic!("the frame placed no bodies for the root {root}"));
    placed
        .iter()
        .find(|prim| prim.local == root)
        .unwrap_or_else(|| panic!("the placed record holds no part for the root {root}"))
        .wants_contact_events
}

// ── The refused replacement ──────────────────────────────────────────────────

/// The turn the review turns the struck prim by: 180 degrees about the vertical
/// axis, in the `[x, y, z, w]` convention whose identity is `[0, 0, 0, 1]`.
///
/// A turn and not a pose, and that is the whole of it. Every one of the four
/// in-place tests in `sync_prim_bodies` compares every field of the record's part
/// against the descriptor's but the one it allows, so a turned part matches none
/// of them and the root takes the fall-through: its locals go into `remove` and
/// its new descriptor into `place`, which is a body replacement and not a gate
/// flip. The part is a one-metre cube, so the turn moves no geometry and the
/// contact the delivery reads lands the same way under it either way.
const CS_TURNED: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

/// One frame handoff run against a request queue at the bound, with the worker
/// parked inside a heartbeat so that nothing is taken off it while the pass runs.
///
/// The deterministic form of the fill the refused-read rig below uses, and the
/// form the refused-replacement cases need: that rig has to refuse the
/// **confirmation read** and no other post, which is a race between the filler's
/// next post and the frame's wake on the batch's answer, and it runs up to
/// `CS_RIG_ATTEMPTS` times to win it. These need **every** post of the pass
/// refused, and a queue at the bound with the worker parked answers that without a
/// race: `Physics::with_scene` posts and blocks, a refused post answers on its own
/// receiver at once and holds no record, so the pass runs to its end on this
/// thread alone.
///
/// The rays are [`CS_SIT_LOCAL`]'s, for the reason the rig gives: a sit ray is a
/// request-queue post that answers on its own receiver, and a local the scene holds
/// no body for moves no body a delivery reads.
///
/// The queue is drained before the helper returns, so the pass after it is not
/// refused for a reason none of the cases names, and the release sender outlives
/// the drain because the worker is parked on the receive end and a sender dropped
/// before it reads would leave it to the shutdown branch [`Physics::hold_worker`]'s
/// own note describes.
fn cs_refused_handoff(physics: &Physics, scene: &mut Scene, wait: Duration) -> usize {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    physics
        .hold_worker(entered_tx, release_rx)
        .expect("the parked heartbeat reaches the worker");
    entered_rx
        .recv_timeout(wait)
        .expect("the worker is inside the held heartbeat");
    let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
    for _ in 0..REQUEST_QUEUE {
        waiting.push(physics.sit_ray_post(
            CS_SIT_LOCAL,
            CS_FALL_AT,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
        ));
    }
    let queued = waiting.len();
    let probe = physics.sit_ray_post(CS_SIT_LOCAL, CS_FALL_AT, [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]);
    assert!(
        matches!(probe.try_recv(), Ok(Err(Refusal::Full))),
        "the request queue took all {queued} posts and the one past them was not refused, so \
         the pass below is answered and the case witnesses a refusal the worker never made"
    );
    hand_to_physics(physics, scene);
    release_tx.send(()).expect("the hold opens");
    let mut pending = queued;
    let mut cursor = 0usize;
    let drained = Instant::now() + wait;
    while pending > 0 {
        for receiver in &mut waiting[cursor..] {
            if receiver.try_recv().is_ok() {
                cursor += 1;
                pending -= 1;
            } else {
                break;
            }
        }
        assert!(
            Instant::now() < drained,
            "{pending} of the {queued} queued sit rays were never answered once the hold \
             opened, so the worker is not serving the request queue again and the passes \
             below would be refused for a reason the case does not name"
        );
        if pending > 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    drop(release_tx);
    queued
}

/// A static scripted part's gate is down while nothing holds a script and up on
/// the pass after the thread publishes its word, and a pass with nothing moved
/// leaves it standing.
///
/// Three assertions and three wrong implementations. The first is the store's
/// `hassound` alone, which answers `false` for a part that is not physical and
/// holds no collision sound — the pre-FIX answer. The second is the refresh: the
/// word is published and the gate does not move until [`hand_to_physics`] takes
/// the flag and marks the root, so a frame that read the mask only at placement
/// would leave this `false` for the life of the region. The third is the
/// level-triggered take: a second pass with nothing moved re-derives and pushes
/// nothing, and the gate stands, so a signal that were edge-triggered and lost a
/// publish between two passes would answer `false` here.
#[test]
fn the_contact_subscription_gate_follows_the_scripts_published_word() {
    let config = Config::parse(CS_INI).expect("the region ini parses");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker starts");
    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();

    let item = cs_item(CS_DOOR_UUID);
    let mut scene = object_scene(
        vec![cs_group(vec![cs_part(
            CS_DOOR_UUID,
            CS_DOOR_AT,
            false,
            false,
            false,
            Some(item),
        )])],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let root = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_DOOR_UUID))
        .expect("the door admits");

    sync_prim_bodies(&physics, &mut scene, true);
    assert!(
        !cs_gate(&scene, root),
        "a static part with no collision sound is subscribed by the store's \
         `hassound` alone, which is the first disjunct of SceneObjectPart.cs 5439 \
         and not the second"
    );

    // The thread publishes the session's declared handlers at the start drive,
    // before the start answers (`thread.rs` 10141), so this is the
    // order a running region sees and not a test's invention.
    runtime.mark(SessionId::Item(item), 0);
    runtime.publish_subscription(SessionId::Item(item), cs_bit(ObjectEvent::CollisionStart));

    hand_to_physics(&physics, &mut scene);
    assert!(
        cs_gate(&scene, root),
        "the word moved and the placed record still carries the pre-script gate"
    );

    hand_to_physics(&physics, &mut scene);
    assert!(
        cs_gate(&scene, root),
        "a pass with nothing moved took the gate away"
    );
}

// ── The take and the derivation ──────────────────────────────────────────────

/// A word published between the take and the derivation is carried by that
/// derivation, and the publication raises the flag again for the pass after.
///
/// `SharedRuntime::take_subscription_change` and the mask read inside
/// `Scene::apply_contact_subscription` are two reads of the same marks with a
/// gap between them, and `hand_to_physics` runs the first and the second in one
/// pass with nothing in between — but the script thread is its own thread (D6)
/// and can publish inside that gap. The argument the two docs make is that the
/// gap costs nothing: the derivation reads the marks as they stand when it reads
/// them, so it carries the intervening word, and the intervening publication
/// raises the flag again, so the next pass derives again and pushes nothing. The
/// argument had no probe. This is it, and the gap is real here because the case
/// calls the two halves of `hand_to_physics` in its own order and publishes
/// between them, which is the only way to put a word in a gap no production line
/// leaves open.
///
/// Three moves and three wrong implementations, and the word's values are chosen
/// so each answer differs from its neighbour. The word stands at **zero** when
/// the take happens and at `collision_start` when the derivation does, so a
/// derivation that read the word as it stood at the take answers `false` and
/// reddens the first assertion; the take is asserted to have happened, which a
/// read that never clears reddens the second; and the last move takes the word
/// back **down** to zero, the direction a stop takes a word out of a group's
/// aggregate as the pin's `RemoveScriptEvents` (`SceneObjectPart.cs` 3212) does,
/// which a publication raising only on a nonzero word or only on a word that
/// grows leaves standing and reddens the third.
#[test]
fn a_word_published_between_the_take_and_the_derivation_is_carried_by_it() {
    let config = Config::parse(CS_INI).expect("the region ini parses");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker starts");
    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();

    let item = cs_item(CS_DOOR_UUID);
    let mut scene = object_scene(
        vec![cs_group(vec![cs_part(
            CS_DOOR_UUID,
            CS_DOOR_AT,
            false,
            false,
            false,
            Some(item),
        )])],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let root = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_DOOR_UUID))
        .expect("the door admits");
    let session = SessionId::Item(item);
    let word = cs_bit(ObjectEvent::CollisionStart);

    sync_prim_bodies(&physics, &mut scene, true);
    assert!(
        !cs_gate(&scene, root),
        "the rig starts subscribed, so the gate below has nothing to follow"
    );

    // The start's publication and the owner's stop inside the same pass: the
    // word stands at zero when the take happens and the flag is up.
    runtime.mark(session, 0);
    runtime.publish_subscription(session, word);
    runtime.publish_subscription(session, 0);

    // The take, on its own — the first half of `hand_to_physics`.
    refresh_contact_subscriptions(&mut scene);
    assert!(
        !runtime.take_subscription_change(),
        "the refresh left the flag standing, so this pass is not the one the gap \
         below belongs to"
    );

    // The intervening publication — the second half of `hand_to_physics` has not
    // run yet, and this is the word the derivation has to find.
    runtime.publish_subscription(session, word);

    sync_prim_bodies(&physics, &mut scene, false);
    assert!(
        cs_gate(&scene, root),
        "the derivation read the word as it stood at the take, which was zero, and not \
         as it stands now, which is collision_start: the stale gate the \
         level-triggered claim says cannot happen"
    );
    assert!(
        runtime.take_subscription_change(),
        "the intervening publication did not raise the flag again, so a pass that took \
         it and then derived would lose that move for good"
    );

    // The same fact over a move down, which is the direction a stop takes. The
    // gate can only follow it if that publication raised the flag the refresh
    // below takes, so this one assertion witnesses the raiser and the
    // derivation together.
    runtime.publish_subscription(session, 0);
    refresh_contact_subscriptions(&mut scene);
    sync_prim_bodies(&physics, &mut scene, false);
    assert!(
        !cs_gate(&scene, root),
        "a word that moved down to zero left the gate standing, so the publication \
         that took it out raised nothing"
    );
    assert!(
        !runtime.take_subscription_change(),
        "the last pass was told twice about one move, which is what an edge-triggered \
         signal would do"
    );
}

/// A part that has fallen away from its stored pose keeps where the worker put
/// it when its subscription gate flips mid-flight.
///
/// The in-place route the gate takes exists for one reason, and the comment on
/// `run.rs`'s first of the four says it: the fall-through below the four removes
/// the bodies and places them again, and a placement gives a body **the stored
/// pose**. For the two static parts the worker tests below drive, that is the
/// same pose they already stand at, so no in-place route at all leaves both
/// green and nothing in the item distinguishes the flip from the fall-through.
/// This case is the one that does. Its part is physical, so the worker moves it
/// and the store does not follow — the divergence
/// `a_falling_collider_reports_its_actors_position_and_velocity` measures for a
/// detect record — and its gate is down until a word arrives, so the flip has
/// somewhere to go. With the gate lifted out of the four comparisons the body
/// keeps the pose the fall left it at; with no in-place route at all the body is
/// recreated at 40 m and the case reddens on the pair of assertions below. The
/// case beside it carries a `llSetBuoyancy` in the same pass, which is the pair
/// the removed `subscription_only` branch could not answer.
///
/// The pin is what the branch is answering: `JoltPrim.SubscribeEvents` and
/// `UnSubscribeEvents` (`JoltPrim.cs` 2286-2296 at Pin9 `41f18f983b`) flip the
/// live body's record and recreate nothing, and `UpdatePhysicsSubscribedEvents`
/// (`SceneObjectPart.cs` 5415-5449) subscribes and unsubscribes an actor and
/// never re-places one.
///
/// The part is physical **and holds no collision sound**, which is the route the
/// review's FIX 1 named and the store's first conjunct cannot reach:
/// `saved_collision_sound_type` (`collision_sounds.rs` 150-158) answers -1 for
/// the invalid asset, and `hassound` is `collision_sound_type >= 0` beside the
/// physics bit, so a part with a sound is already subscribed and has no flip to
/// make.
#[test]
fn a_part_that_has_fallen_keeps_the_pose_the_worker_put_it_at_when_its_gate_flips() {
    let config = Config::parse(CS_INI).expect("the region ini parses");
    let physics = Physics::start(&config, 1.0 / 11.0).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let item = cs_item(CS_PHYS_UUID);
    let mut part = cs_part(CS_PHYS_UUID, CS_PHYS_AT, true, false, false, Some(item));
    part.collision_sound_type = -1;

    let mut scene = object_scene(
        vec![cs_group(vec![part])],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let root = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_PHYS_UUID))
        .expect("the part admits");
    let live_z = |physics: &Physics| {
        physics
            .scene_prim_state(root)
            .expect("the prim readout")
            .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {root}"))
            .position[2]
    };

    sync_prim_bodies(&physics, &mut scene, true);
    assert!(
        !cs_gate(&scene, root),
        "a physical part with no collision sound is subscribed by the store's `hassound` \
         alone, whose first conjunct is `collision_sound_type >= 0`, so this flip has \
         nothing to flip"
    );

    for _ in 0..CS_PHYS_BEATS {
        let stepped = physics
            .heartbeat(1.0 / 11.0)
            .expect("the worker takes the heartbeat");
        assert_eq!(stepped.count, 1, "rate 0 is one step per heartbeat");
    }

    // The divergence, measured and not assumed. The store kept the placement and
    // the body has fallen away from it, which is the condition the fall-through
    // destroys; a rig that had not got there would pass with the branch removed.
    let stored_z = scene
        .objects
        .part_pose(root)
        .expect("the store holds the placed part")
        .world_position[2];
    assert_eq!(
        stored_z, CS_PHYS_AT[2],
        "the store moved with the body, so the two have not parted company"
    );
    let before = live_z(&physics);
    let dropped = stored_z - before;
    assert!(
        (CS_DIVERGED..9.0).contains(&dropped),
        "the body fell {dropped} m in {} heartbeats of 1/11 s and is still in the air, \
         so the actor and the store have parted company and this case is not vacuous. \
         Free fall under the region's -9.80665 covers about 5.8 m of that window",
        CS_PHYS_BEATS
    );

    // The flip, mid-flight: the word a start publishes (`thread.rs` 10141) or a
    // state change moves (`thread.rs` 4904), the refresh marks the root and the
    // sync re-derives it. One pass, as `hand_to_physics` runs it.
    runtime.mark(SessionId::Item(item), 0);
    runtime.publish_subscription(SessionId::Item(item), cs_bit(ObjectEvent::CollisionStart));
    hand_to_physics(&physics, &mut scene);

    assert!(
        cs_gate(&scene, root),
        "the word moved and the placed record still carries the pre-script gate, so the \
         flip below had nothing to flip"
    );

    let after = live_z(&physics);
    assert!(
        after <= before,
        "the flip put the body back at its stored pose: {} m before it and {} m after, \
         against a stored {} m. A gate flip leaves the body alone, as \
         JoltPrim.SubscribeEvents (JoltPrim.cs 2286-2296 at Pin9) flips the live \
         body's record and recreates nothing",
        before,
        after,
        stored_z
    );
    assert!(
        stored_z - after > CS_DIVERGED,
        "the body stands {} m under its stored pose after the flip, where the \
         fall-through's remove-and-place would have stood it {} m over: a script that \
         changed state mid-fall would have put the part back where it started",
        stored_z - after,
        stored_z
    );
}

// ── The combined change and the chunked dispatch ─────────────────────────────

/// A `llSetBuoyancy` and a handler word in one pass: the part that has fallen
/// keeps where the worker put it, and both halves of the mark reach the record.
///
/// Q932 review FIX 1, and the case the one above cannot stand in for. That one
/// flips the gate alone, which is the one difference the old `subscription_only`
/// branch answered; this one carries **both** into one mark, which is what a
/// script does when it sets a buoyancy and enters a state holding a collision
/// handler. The two writers are the pin's and neither knows about the other:
/// `llSetBuoyancy` writes the stored overlay and the live actor together
/// (`scene_move_hover_buoyancy.rs` 354 and 359, from `SceneObjectPart.cs`
/// 1754-1757) and leaves the record the part was placed with, while the state's
/// own word arrives through `refresh_contact_subscriptions`, which marks every
/// placed root whatever else moved on the pass.
///
/// Before the FIX the four in-place tests each answered one kind of difference
/// and the pair matched none of them, so the pass took the fall-through: the
/// body was removed and placed again, and a placement gives a body the **stored**
/// pose. The review measured that jump on this same rig, 34.127598 m back to the
/// 40 m the part was rezzed at. The pin updates both on the existing actor and
/// recreates nothing (`SceneObjectPart.cs` 1754-1757 and `JoltPrim.cs`
/// 2571-2580 at Pin10 `7dbaf74dd6`), so the pose pair below is the pin's.
///
/// No heartbeat runs between the two reads, so a body the pass kept answers the
/// same height it answered before and a body the pass recreated answers the
/// stored one: the tolerance is a float's width and not a budget. The buoyancy
/// figure is the review's own and this rig lays no water plane, so 0.25 changes
/// the descriptor and not the trajectory — which is what makes the pair a
/// witness of the route and not of the physics. The last assertion is the FIX's
/// own and not the pin's: the record now carries the new buoyancy **and** the
/// new gate, one pass having taken both, where the fall-through took the gate
/// and threw the pose away and a `subscription_only`-shaped route would have
/// taken the pose and thrown the gate away.
#[test]
fn a_buoyancy_write_and_a_handler_word_in_one_pass_keep_a_fallen_part_where_it_is() {
    let config = Config::parse(CS_INI).expect("the region ini parses");
    let physics = Physics::start(&config, 1.0 / 11.0).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let item = cs_item(CS_PHYS_UUID);
    let mut part = cs_part(CS_PHYS_UUID, CS_PHYS_AT, true, false, false, Some(item));
    part.collision_sound_type = -1;

    let mut scene = object_scene(
        vec![cs_group(vec![part])],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let root = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_PHYS_UUID))
        .expect("the part admits");
    let live_z = |physics: &Physics| {
        physics
            .scene_prim_state(root)
            .expect("the prim readout")
            .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {root}"))
            .position[2]
    };

    sync_prim_bodies(&physics, &mut scene, true);
    assert!(
        !cs_gate(&scene, root),
        "a physical part with no collision sound is subscribed by the store's `hassound` \
         alone, whose first conjunct is `collision_sound_type >= 0`, so this flip has \
         nothing to flip"
    );

    for _ in 0..CS_PHYS_BEATS {
        let stepped = physics
            .heartbeat(1.0 / 11.0)
            .expect("the worker takes the heartbeat");
        assert_eq!(stepped.count, 1, "rate 0 is one step per heartbeat");
    }

    let stored_z = scene
        .objects
        .part_pose(root)
        .expect("the store holds the placed part")
        .world_position[2];
    assert_eq!(
        stored_z, CS_PHYS_AT[2],
        "the store moved with the body, so the two have not parted company"
    );
    let before = live_z(&physics);
    let dropped = stored_z - before;
    assert!(
        (CS_DIVERGED..9.0).contains(&dropped),
        "the body fell {dropped} m in {} heartbeats of 1/11 s and is still in the air, \
         so this case is not vacuous",
        CS_PHYS_BEATS
    );

    // The buoyancy, through the handler and before the word: the stored overlay
    // and the actor it holds, both, and the record the part was placed with
    // neither. `llSetBuoyancy` is the pin's `SceneObjectPart.Buoyancy`
    // (1730-1758), which stores `m_buoyancy` on every path and writes
    // `PhysActor.Buoyancy` where there is one.
    assert_eq!(
        scene.scene_call(&cs_buoyancy_call(root, CS_BUOYANCY), None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void),
        "the handler answered anything but the pin's void"
    );
    assert_eq!(
        scene.objects.buoyancy(root),
        CS_BUOYANCY,
        "the stored overlay did not take the write, so the diff below has no buoyancy \
         difference to carry and this case is the gate-alone one beside it"
    );
    assert_eq!(
        scene.buoyancy_forwarded,
        vec![(root, CS_BUOYANCY)],
        "the handler did not write the actor it holds, so the live half of the pair is \
         missing and only the record's copy moved"
    );

    // The word, on the same pass: `hand_to_physics` runs the refresh, which
    // marks every placed root, and the sync below.
    runtime.mark(SessionId::Item(item), 0);
    runtime.publish_subscription(SessionId::Item(item), cs_bit(ObjectEvent::CollisionStart));
    hand_to_physics(&physics, &mut scene);

    assert!(
        cs_gate(&scene, root),
        "the word moved and the placed record still carries the pre-script gate, so the \
         pair below had nothing to carry with it"
    );
    let after = live_z(&physics);
    assert!(
        (after - before).abs() <= 1.0e-3,
        "the pass moved the body {} m between two reads with no heartbeat between them: \
         {} m before and {} m after, against a stored {} m. A combined buoyancy and gate \
         change has to take the in-place route, as the pin updates both on the existing \
         actor (SceneObjectPart.cs 1754-1757 and JoltPrim.cs 2571-2580 at Pin10)",
        (after - before).abs(),
        before,
        after,
        stored_z
    );
    assert!(
        stored_z - after > CS_DIVERGED,
        "the body stands {} m under its stored pose after the pass, where the \
         fall-through's remove-and-place would have stood it {} m over",
        stored_z - after,
        stored_z
    );

    // Both halves in the record, which is what makes one pass one pass.
    let recorded = scene
        .physics_placed
        .get(&root)
        .unwrap_or_else(|| panic!("the frame placed no bodies for the root {root}"));
    let prim = recorded
        .iter()
        .find(|prim| prim.local == root)
        .expect("the placed record holds no part for the root");
    assert_eq!(
        prim.dynamics.map(|dynamics| dynamics.buoyancy),
        Some(CS_BUOYANCY),
        "the record kept the placement's buoyancy, so the in-place route answered the \
         gate and dropped the edit the handler had already written to the actor"
    );
}

// ── The two workers ──────────────────────────────────────────────────────────

/// A static scripted part is told of a contact by a physical part that falls on
/// it, through the region frame and the real worker.
///
/// This is the review's first case and the only one that witnesses the whole
/// chain: the frame places both bodies, Jolt reports the contact for a prim the
/// store would not have subscribed before FIX 1, `collision.rs`'s
/// `is_subscribed_prim` admits it, the delivery crosses the bounded post and
/// `drain_collision_deliveries`, `collision_sound` commits the part's
/// `m_lastColliders` and `raise_object_events` posts the start, and a running
/// LSL script says the line. Every one of those sits behind the worker's own
/// decision about who hears a contact, which is the decision this item fixes, so
/// the cut table and the gate test above cannot stand in for it.
///
/// The expected key is the drop's own uuid, which is what the pin's
/// `CreateDetObject(SceneObjectPart)` fills `keyUUID` at 2852. The two
/// trailing words are the review's second NIT: they hold that the same
/// record's pose and velocity come off the worker's live readout and not
/// off the stored field, which is what `det_object_part`'s actor branch
/// decides off `SceneObjectPart.cs` 882 and 1055. The drop is physical, so
/// 1055's gate is open and both words must be `actor`.
#[test]
fn a_static_scripted_part_is_told_of_a_contact_by_a_physical_part_that_falls_on_it() {
    let door = Uuid::from_u128(CS_DOOR_UUID);
    let drop = Uuid::from_u128(CS_DROP_UUID);
    let item = cs_item(CS_DOOR_UUID);
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![
            cs_group(vec![cs_part(
                CS_DOOR_UUID,
                CS_DOOR_AT,
                false,
                false,
                false,
                Some(item),
            )]),
            cs_group(vec![cs_part(
                CS_DROP_UUID,
                CS_DROP_AT,
                true,
                false,
                false,
                None,
            )]),
        ]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(CS_INI).expect("the region ini parses"),
    )
    .expect("the frame starts");

    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: item,
                part_id: door,
                asset_id: Uuid::nil(),
            },
            cs_script("door", Some(CS_DROP_AT[2])).as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the start was accepted")
        .blocking_wait()
        .expect("the start answered");
    match outcome {
        RegionScriptOutcome::Started { .. } => {}
        other => panic!("the door's script did not start: {other:?}"),
    }

    // The word was published before the start answered, so the refresh takes it
    // on the next pass and the gate is up by the pass after. Three passes is
    // 273 ms against the drop's fifty, which is the margin the header states.
    wait_frames(&frame, 3);

    let got = cs_first_line(&rx, "the door", CsSink::default());
    assert_eq!(
        got.says[0],
        format!("door 1 key {drop} actor actor"),
        "the door's first line is the pin's `collision_start` over the drop's own \
         key (SceneObjectPart.cs 2852 at Pin10 7dbaf74dd6); the run said {:?} and \
         completed {} state entries",
        got.says,
        got.settled
    );
}

/// The scene bridge the avatar rig's script thread runs under.
///
/// A frame installs `FrameBridge` over its own request channel, and this rig has
/// no frame: it holds the `Scene` on the test thread and drives it by hand, so
/// there is no frame thread for a call to be routed to. Without a bridge the
/// entry refuses every scene call with the host's own text
/// (`executor.rs` 8854, `"scene call without a host: the script is not a region
/// script"`) and answers `SCENE_KILL`, which is what this test reddened on
/// before the bridge went in. `ossl_attach_replay.rs` 654-672 owns a raw scene
/// the same way for its seven `ossl` handlers, and this is that shape.
///
/// The call it has to carry is the script's `llDetectedKey`: a scene call and
/// not a drive-side one, per the binding's own marker
/// (`bindings/detected_key.cpp` 50, `id=49301 name=DETECTED_KEY … scene=read`,
/// and the `scene_invoke` at 56), whereas `llSay` reaches the drive's outbox
/// through `ll_start_say` (`executor.rs` 1884) and so needs no bridge at all.
/// The answer therefore comes back through `Scene::scene_call`, whose
/// `SCENE_DETECTED_KEY` arm reads the running event's detect array from the
/// shared runtime (`frame.rs` 38615 and `scene_detected_pose.rs` 63-71) — the
/// array the script thread published for this session, which is why the rig sets
/// `scene.script_runtime` and why the key the script says is the presence's and
/// not a default.
struct CsBridge {
    calls: mpsc::Sender<(SceneCall, mpsc::Sender<SceneAnswer>)>,
}

impl SceneBridge for CsBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let (reply, answered) = mpsc::channel();
        self.calls
            .send((call, reply))
            .unwrap_or_else(|error| panic!("the rig's scene side is gone: {error}"));
        answered
            .recv()
            .unwrap_or_else(|error| panic!("the rig's scene side dropped the call: {error}"))
    }
}

/// A static scripted part is told of an avatar that lands on it, over the rig
/// `avatar_collision.rs` places an arrival above.
///
/// The review's second case, and the one the C# oracle cannot record:
/// `CreateDetObject(ScenePresence)` (2864-2884) reads `av.ControllingClient` at
/// 2870 and 2876 and the oracle's `NewPresence` builds none, which is the gap
/// `collision_raise_replay.rs`'s header names and `docs/found/Q932.md` records.
/// A live rig reaches the branch, so the key here is the presence's own uuid and
/// not a part's.
///
/// This one carries no live-pose witness, and the reason is in `cs_script`: the
/// presence branch fills its record from `avatar.pose`, the frame's own mirror of
/// the presence, and not from the worker's readout, so a position or velocity
/// word here would test the character leg's pose mirror and not the read this
/// item is about.
///
/// The platform is static and scripted, which is the whole of FIX 1 over an
/// avatar: `hassound` is false for it, so before this item the worker was never
/// told to report a contact against it and the avatar's landing said nothing.
#[test]
fn a_static_scripted_part_is_told_of_an_avatar_that_lands_on_it() {
    let config = Config::parse(CS_INI).expect("the region ini parses");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker starts");
    let cells = vec![CS_TERRAIN; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let item = cs_item(CS_DOOR_UUID);
    let (half, centre) = CS_PLATFORM;
    let mut platform = cs_part(CS_DOOR_UUID, centre, false, false, false, Some(item));
    // The platform's own extents, as `avatar_collision.rs`'s `platform_group`
    // writes them: the part is a box of `half * 2` metres about its centre.
    platform.shape.scale = [half[0] * 2.0, half[1] * 2.0, half[2] * 2.0];

    let mut scene = object_scene(
        vec![cs_group(vec![platform])],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.pose_owner = PoseOwner::Characters;
    let mut map = Heightmap::from_cells(REGION_SIZE[0] as i32, REGION_SIZE[1] as i32, cells);
    let agent = Uuid::from_u128(CS_AVATAR_UUID);
    arrive_in(&mut scene, agent, [centre[0], centre[1], CS_TERRAIN + 3.0]);
    scene.character_extent = region_extent(Some(&map));

    let thread = Arc::new(ScriptThread::start().expect("the script thread starts"));
    let runtime = thread.shared_runtime();
    scene.script_clock.thread = Some(Arc::clone(&thread));
    scene.script_runtime = Some(Arc::clone(&runtime));

    sync_prim_bodies(&physics, &mut scene, true);

    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let routing = StartRouting {
        object: Uuid::from_u128(CS_DOOR_UUID),
        flags: 0,
        layout: shipped_layout(),
    };
    // The bridge goes on before the start, and the start is synchronous, so its
    // script must make no scene call while the test thread waits for it to
    // answer. It makes none: the state entry is empty, which is the other reason
    // `cs_script` carries one, and a rig that later gives the entry a call to
    // make would hang here rather than fail — the reason `CsBridge`'s doc names
    // `executor.rs` 8854 as the symptom and not the cause.
    let (calls_tx, calls_rx) = mpsc::channel();
    thread
        .set_scene_bridge(Arc::new(CsBridge { calls: calls_tx }) as Arc<dyn SceneBridge>)
        .expect("the rig's scene bridge installed");
    let start = thread
        .region_start(
            item,
            Uuid::nil(),
            cs_script("platform", None).as_bytes(),
            0,
            true,
            sink,
            routing,
            None,
        )
        .expect("the start was accepted");
    assert!(
        start.ran_state_entry,
        "the platform's state entry did not run to completion"
    );

    let root = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_DOOR_UUID))
        .expect("the platform admits");
    hand_to_physics(&physics, &mut scene);
    assert!(
        cs_gate(&scene, root),
        "the platform's gate did not follow the word the start published"
    );

    let mut got = CsSink::default();
    let deadline = Instant::now() + CS_WAIT;
    let mut frames = 0u32;
    while got.says.is_empty() {
        assert!(
            Instant::now() < deadline && frames < CS_SETTLE,
            "the platform said nothing within {CS_WAIT:?} over {frames} frames; the run \
             completed {} state entries and said {:?}",
            got.settled,
            got.says
        );
        let pose = take_physics_heartbeat(&physics, &mut scene, Some(&map))
            .expect("the frame's post reaches the worker");
        scene
            .time_dilation
            .store(pose.time_dilation_bits, Ordering::Release);
        tick(&mut scene, Some(&mut map), 1);
        frames += 1;
        // The drive's scene calls, answered on the test thread because this rig
        // has no frame thread to answer them. `Scene::scene_call` is the frame's
        // own handler for one id and is crate-private, so a rig built on a raw
        // `Scene` calls it the way `ossl_attach_replay.rs` 1024 does; the map and
        // the worker go with it because the frame passes them, and `llDetectedKey`
        // reads neither — the detect array comes from the shared runtime the
        // script thread published — but a handler that does read them must not
        // find a rig that withheld them.
        while let Ok((call, reply)) = calls_rx.try_recv() {
            let answer = scene.scene_call(&call, Some(&map), Some(&physics));
            let _ = reply.send(answer);
        }
        while let Ok(note) = rx.try_recv() {
            cs_note(note, "the platform", &mut got);
        }
    }
    assert_eq!(
        got.says[0],
        format!("platform 1 key {agent}"),
        "the platform's first line is the pin's `collision_start` over the \
         presence's own key (SceneObjectPart.cs 2869 at Pin10 7dbaf74dd6); the run \
         said {:?} over {frames} frames",
        got.says
    );
}

// ── The chunked dispatch ─────────────────────────────────────────────────────

/// Four gates over three body slots reach the worker as chunks that cover all
/// four, and the worker answers every one of them.
///
/// Q932 review FIX 2, first half. `physics.contact-batch` admits a batch against
/// the scene's **body slots** and the entries count **parts**, and a welded child
/// takes an entry without taking a slot: two prims welded and two more placed
/// under `[Jolt] MaxBodies = 4` is four entries against three slots. The
/// review's own measurement is that the worker answered a subscription write for
/// each of the four locals on its own and refused the same four sent together,
/// "before any write".
///
/// The witness is the worker and not the record, and the reason is that the
/// record cannot tell the two implementations apart: `physics_placed` claims the
/// new gate whether the batch was answered or refused, which is the second half
/// of the FIX and the case below. What the record cannot answer the delivery post
/// does. `JoltScene.IsSubscribedPrim` (`JoltScene.cs` 3428-3429 at Pin9
/// `41f18f983b`) asks the struck part's own `SubscribedEvents()`, which reads
/// that part's `_subscribedMs` (`JoltPrim.cs` 2296), and the tracker adds a
/// collider only for a side that resolves to a subscribed prim
/// (`collision.rs` 396-401) — so a body the worker was never told to report is a
/// body whose contacts reach no one, and the report is the worker's own copy of
/// the gate and not the frame's claim about it. Every part here is placed
/// soundless, which takes away the store's first disjunct of 5439, so each
/// subscription in this rig comes from the pass below and from nothing else.
///
/// The shape is the review's with the faller welded and the struck side solo, and
/// both halves of that are forced. A welded linkset is the only way parts can
/// outnumber slots — four unwelded parts is four bodies, `physics.scene-bodies`
/// admits `MaxBodies` less the terrain's body, and the two numbers are then equal
/// and the batch is admitted — and the review's two prims welded and two more
/// placed is one body and two, which leaves room under `MaxBodies = 4` for the
/// fall that makes the contact. The struck side is two solos rather than one pair
/// because a solo's actor is its own local, so the delivery names a part this rig
/// placed by name; a welded struck side would name a compound child and add a
/// resolution question this FIX is not about.
///
/// The two placement stages are the review's order and not the test's invention,
/// and the assertion under them is what makes that honest: without the weld
/// between the stages the fourth part is refused by the body table, trimmed out
/// of the record by `reconcile_placed`, and the batch below is three entries
/// against three slots, which is admitted and witnesses nothing.
#[test]
fn four_gates_over_three_body_slots_reach_the_worker_as_chunks() {
    let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
    let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let fall_item = cs_item(CS_FALL_ROOT_UUID);
    let anvil_a_item = cs_item(CS_ANVIL_A_UUID);
    let anvil_b_item = cs_item(CS_ANVIL_B_UUID);
    let mut scene = object_scene(
        vec![
            cs_weld(
                &[CS_FALL_ROOT_UUID, CS_FALL_CHILD_UUID],
                CS_FALL_AT,
                true,
                &[Some(fall_item), None],
            ),
            cs_weld(
                &[CS_ANVIL_A_UUID],
                CS_ANVIL_A_AT,
                false,
                &[Some(anvil_a_item)],
            ),
            cs_weld(
                &[CS_ANVIL_B_UUID],
                CS_ANVIL_B_AT,
                false,
                &[Some(anvil_b_item)],
            ),
        ],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let local = |uuid: u128| {
        scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(uuid))
            .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"))
    };
    let fall_root = local(CS_FALL_ROOT_UUID);
    let fall_child = local(CS_FALL_CHILD_UUID);
    let anvil_a = local(CS_ANVIL_A_UUID);
    let anvil_b = local(CS_ANVIL_B_UUID);
    let roots = [fall_root, anvil_a, anvil_b];

    // The first stage: the faller's pair, alone, so that its two bodies fit
    // beside the terrain's.
    assert!(
        scene.physics_placed.is_empty(),
        "a hand-built scene arrives with its roots already marked for the sync, so this \
         stage places the whole region and the rig measures a body table it never meant \
         to fill"
    );
    assert!(
        scene
            .objects
            .set_text(fall_root, Some("Faller".to_owned()), None),
        "the edit that marks the faller's root for the sync"
    );
    sync_prim_bodies(&physics, &mut scene, false);
    assert_eq!(
        scene
            .physics_placed
            .get(&fall_root)
            .map(|prims| prims.len()),
        Some(2),
        "the faller's pair is not placed as two parts, so the weld below has nothing to \
         take two bodies from"
    );
    physics
        .heartbeat(CS_CHUNK_STEP)
        .expect("the worker takes the heartbeat");
    let welded = physics
        .scene_prim_state(fall_child)
        .expect("read")
        .expect("the child is in the scene");
    assert!(
        welded.welded && !welded.body,
        "the drain did not weld the pair into its root's compound, so it still holds two \
         of the three slots and the stage below cannot place the struck pair beside it"
    );

    // The second stage: the review's two more, which now fit because the weld
    // gave one of the faller's two bodies back.
    assert!(
        scene
            .objects
            .set_text(anvil_a, Some("Anvil".to_owned()), None)
            && scene
                .objects
                .set_text(anvil_b, Some("Anvil".to_owned()), None),
        "the edits that mark the struck pair for the sync"
    );
    sync_prim_bodies(&physics, &mut scene, false);
    assert_eq!(
        scene.physics_placed.len(),
        3,
        "the struck pair is not placed beside the faller"
    );

    for root in roots {
        assert!(
            !cs_gate(&scene, root),
            "a soundless part is subscribed by the store's `hassound` alone, whose first \
             conjunct is `collision_sound_type >= 0`, so the pass below has nothing to move"
        );
    }

    // One word per root, and 5425-5429's merge carries the faller's to both of
    // its members: four entries for the pass against three body slots.
    for item in [fall_item, anvil_a_item, anvil_b_item] {
        runtime.mark(SessionId::Item(item), 0);
        runtime.publish_subscription(SessionId::Item(item), cs_bit(ObjectEvent::CollisionStart));
    }
    hand_to_physics(&physics, &mut scene);

    // The record claims all four, which it does whichever way the batch went and
    // which is why the witness below is the worker's and not this.
    for root in roots {
        assert!(
            cs_gate(&scene, root),
            "the pass did not carry the words, so there is no four-entry batch below to \
             chunk and this case is vacuous"
        );
    }

    let struck = [anvil_a, anvil_b];
    let faller_z = || {
        physics
            .scene_prim_state(fall_root)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let mut deliveries = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    let mut reported = 0usize;
    let deadline = Instant::now() + CS_WAIT;
    let mut beats = 0u32;
    while seen.is_empty() {
        assert!(
            Instant::now() < deadline && beats < CS_CHUNK_BEATS,
            "the struck pair was told of nothing in {beats} heartbeats of \
             {CS_CHUNK_STEP:.3} s and the worker reported {reported} deliveries in all, \
             none of them against it, with the faller at {} m against a placement of {} \
             m: either the worker holds no subscription for the struck pair, which is \
             what one batch of four entries against three body slots does before any \
             setter runs, or the faller never reached it",
            faller_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
            CS_FALL_AT[2]
        );
        physics
            .heartbeat(CS_CHUNK_STEP)
            .expect("the worker takes the heartbeat");
        beats += 1;
        deliveries.clear();
        physics.collision_deliveries(&mut deliveries);
        reported += deliveries.len();
        for delivery in &deliveries {
            if struck.contains(&delivery.prim) && !seen.contains(&delivery.prim) {
                seen.push(delivery.prim);
            }
        }
    }
}

/// A gate the worker did not answer is not recorded as answered, so the next
/// pass sends it again instead of skipping it against a claim nobody took.
///
/// Q932 review FIX 2, second half, in the review's own words: the frame had
/// already recorded the new gates and only logged the error, "so later refreshes
/// with the same masks skip the lost updates". A record that claims a gate the
/// worker never took is worse than no record, because the diff reads it — the
/// next pass derives the same descriptors, finds the record already carrying the
/// new gate and skips the root, and the subscription is lost for the life of the
/// region.
///
/// The refusal has to be forced, and a gone worker is the way that forces it
/// without changing what is under test: chunking at the seam's own bound makes a
/// *live* worker refuse nothing, which is the first half of the FIX and the case
/// above. [`Physics::stop`] is the state `worker_is_gone` names, the state a
/// region shutdown leaves, and the one that method's own doc says drives the arms
/// that read it.
///
/// The four parts are the review's four locals and they are unwelded, which is
/// why this rig's ini carries one body more than the chunking rig's: four parts
/// and the terrain's body are five, and a part the body table refused would be
/// trimmed out of the record by `reconcile_placed` before the gate ever moved.
/// The batch this sends is four entries against four slots — one chunk, which a
/// live worker admits — so the refusal here comes from the worker being gone and
/// not from the bound, and the two halves of the FIX are witnessed apart. The
/// record's four parts are the second assertion's, and they are the half this rig
/// exists for: a root held back keeps the bodies' claim, because the sit route
/// reads this record as the pin reads `PhysActor != null` and only the gate is
/// the worker's to answer for.
///
/// The last assertion is the eighth round's and not FIX 2's. This case is the only
/// one that reaches the chunk's gone arm, so it is the case that witnesses the exit
/// that arm took, and both directions of it are measured: lifted to
/// `gate_became_unconfirmed` the batch's four locals stay in the set and the
/// assertion below is the one that reddens, and drained the case still passes, the
/// rig reaching the arm with an empty set. What the assertion witnesses is the
/// branch and not the drain, and the drain over a set that is not empty is claimed
/// by no case.
#[test]
fn a_gate_the_worker_did_not_answer_is_not_recorded_as_answered() {
    let config = Config::parse(CS_TIGHT_INI).expect("the region ini parses");
    let mut physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let item = cs_item(CS_TIGHT_ROOT_UUID);
    let mut scene = object_scene(
        vec![cs_weld(
            &[
                CS_TIGHT_ROOT_UUID,
                CS_TIGHT_CHILD_UUID,
                CS_TIGHT_THIRD_UUID,
                CS_TIGHT_FOURTH_UUID,
            ],
            CS_DOOR_AT,
            false,
            &[Some(item), None, None, None],
        )],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let root = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_TIGHT_ROOT_UUID))
        .expect("the linkset admits");

    sync_prim_bodies(&physics, &mut scene, true);
    assert_eq!(
        scene.physics_placed.get(&root).map(|prims| prims.len()),
        Some(4),
        "the body table took one of the four parts, so the batch below is three entries \
         and this case is not the four the review measured"
    );
    assert!(
        !cs_gate(&scene, root),
        "a soundless linkset is subscribed by the store's `hassound` alone, so this pass \
         has no gate to refuse"
    );

    // The worker goes, and everything after this line is an error arm.
    physics.stop();

    runtime.mark(SessionId::Item(item), 0);
    runtime.publish_subscription(SessionId::Item(item), cs_bit(ObjectEvent::CollisionStart));
    // The two calls of the route under test and not [`hand_to_physics`]: the rest
    // of that one reads the worker for complexity refusals, camera rays, water,
    // inertia and sit rays, and this case has stopped it on purpose. The refresh
    // takes the word and marks the root, and the sync is the pass.
    refresh_contact_subscriptions(&mut scene);
    sync_prim_bodies(&physics, &mut scene, false);

    assert!(
        !cs_gate(&scene, root),
        "the worker was gone and the record claims the gate anyway, so the next pass \
         derives the same descriptors, finds the record already carrying the new gate and \
         skips the root for good — the lost update the review names"
    );
    let recorded = scene
        .physics_placed
        .get(&root)
        .unwrap_or_else(|| panic!("the frame placed no bodies for the root {root}"));
    assert_eq!(
        recorded.len(),
        4,
        "the refused pass took the bodies' claim with it: the record the sit route reads \
         as the pin reads `PhysActor != null` must still hold every placed part, and only \
         the gate is the worker's to answer for"
    );
    // And the set, on the eighth round's exit and not on FIX 2's: the chunk came
    // back refused before its first setter and the worker is gone, so the arm
    // takes its exit branch and not its door in. The case is the only one that
    // reaches the branch, which is why the witness is an assertion here and not a
    // case of its own. Both directions are measured and not argued: the branch
    // lifted to `gate_became_unconfirmed` puts the batch's four locals in the set
    // and this is the line that reddens them, and the drain removed leaves the
    // case passing, the set having been empty before the arm ran.
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the gone worker's refused chunk left a local in the uncertain set, so a \
         thread that cannot answer anything is asked again every handoff for the \
         life of the region, each asking one frame and one chunk and logging a \
         refusal that cannot be answered: the set still holds {}",
        scene
            .physics_gate_uncertain
            .iter()
            .map(|local| local.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    );
}

/// An unconfirmed gate stays pending across frames, and a live worker that
/// refused it is told once the queue has room again.
///
/// Q932 review FIX 3, in the review's own words: "A temporary refusal still
/// loses collision subscriptions." FIX 2 kept the record honest — a root the
/// worker did not answer keeps the gate it was placed with, so the next
/// derivation sees the same move — but the next derivation was the half that was
/// missing. [`sync_prim_bodies`] consumes the dirty roots at its top and
/// [`refresh_contact_subscriptions`] consumes the script thread's one-shot word,
/// so a pass whose batch was refused leaves the root unmarked with **both** marks
/// spent: the script still in the same state, the next frame raises nothing and
/// returns at its empty-marks test, and the subscription is lost for the life of
/// the region however live the worker is.
///
/// The refusal is a live worker's full request queue, and not the bound and not a
/// gone worker, because those two are already witnessed and the two halves of
/// FIX 2 have to stay apart. Chunking at the seam's own cap makes a live worker
/// refuse nothing — that is FIX 2's first half, the case above — and
/// [`Physics::stop`] is the state `worker_is_gone` names, which never returns
/// capacity and is the case beside this one. What is left is the queue, and it is
/// filled the way this crate's refused-post replay fills the script thread's:
/// [`Physics::hold_worker`] parks the worker inside a heartbeat, between the
/// camera-ray drain and the step, so it takes nothing off the request queue, and
/// [`REQUEST_QUEUE`] sit-ray posts then land and the one past them answers its own
/// [`Refusal::Full`]. Nothing here stands in for the refusal. The post the frame
/// makes is refused by the real channel at its real depth, by a worker that is
/// real, running and holds the region's bodies.
///
/// The rig is the review's four-part contact case and the witness is the worker's.
/// The faller rests on the struck pair at 1.5 m and the pair is told, which is the
/// delivery `JoltScene.IsSubscribedPrim` (`JoltScene.cs` 3428-3429 at Pin9) makes
/// only for a side that resolved to a subscribed prim. On the tree the review read
/// the fall reached 1.5000 m from its 3 m placement and the worker reported
/// **zero** deliveries in 120 heartbeats: the contact happened and nobody was
/// told. The same case with the queue available throughout passes.
///
/// The retry itself is Ferroan's and has no counterpart at the pin.
/// `UpdatePhysicsSubscribedEvents` (`SceneObjectPart.cs` 5415-5449 at Pin10
/// `7dbaf74dd6`) is a direct call on the part's own `PhysicsActor`: it returns
/// at `pa == null` and otherwise takes the handler off and puts it back behind
/// `hassound || CombinedEvents != 0`, taking no lock, posting to no queue and
/// failing no way. The pin therefore has no refused batch to recover and no
/// rule for one, and what is ported here is the gate and the words. Pending
/// across frames is Ferroan's answer to a refusal its own request queue can
/// produce — [`REQUEST_QUEUE`] waiting requests under `physics.request-queue` —
/// and the pin's cannot, so the expectation this case holds is the review's
/// measurement and not a figure read off the reference.
#[test]
fn an_unconfirmed_gate_stays_pending_and_is_retried_once_capacity_returns() {
    let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
    let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let fall_item = cs_item(CS_FALL_ROOT_UUID);
    let anvil_a_item = cs_item(CS_ANVIL_A_UUID);
    let anvil_b_item = cs_item(CS_ANVIL_B_UUID);
    let mut scene = object_scene(
        vec![
            cs_weld(
                &[CS_FALL_ROOT_UUID, CS_FALL_CHILD_UUID],
                CS_FALL_AT,
                true,
                &[Some(fall_item), None],
            ),
            cs_weld(
                &[CS_ANVIL_A_UUID],
                CS_ANVIL_A_AT,
                false,
                &[Some(anvil_a_item)],
            ),
            cs_weld(
                &[CS_ANVIL_B_UUID],
                CS_ANVIL_B_AT,
                false,
                &[Some(anvil_b_item)],
            ),
        ],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let local = |uuid: u128| {
        scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(uuid))
            .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"))
    };
    let fall_root = local(CS_FALL_ROOT_UUID);
    let fall_child = local(CS_FALL_CHILD_UUID);
    let anvil_a = local(CS_ANVIL_A_UUID);
    let anvil_b = local(CS_ANVIL_B_UUID);
    let roots = [fall_root, anvil_a, anvil_b];

    // The chunking case's two placement stages and its weld check, unchanged: the
    // faller's pair alone so its two bodies fit beside the terrain's, one
    // heartbeat to weld them into one slot, then the struck pair beside the
    // compound. Without the weld the fourth part is refused by the body table and
    // trimmed out of the record, and the batch below is three entries against
    // three slots — admitted, and this case would witness a refusal it never sent.
    assert!(
        scene.physics_placed.is_empty(),
        "a hand-built scene arrives with its roots already marked for the sync, so this \
         stage places the whole region and the rig measures a body table it never meant \
         to fill"
    );
    assert!(
        scene
            .objects
            .set_text(fall_root, Some("Faller".to_owned()), None),
        "the edit that marks the faller's root for the sync"
    );
    sync_prim_bodies(&physics, &mut scene, false);
    assert_eq!(
        scene
            .physics_placed
            .get(&fall_root)
            .map(|prims| prims.len()),
        Some(2),
        "the faller's pair is not placed as two parts, so the weld below has nothing to \
         take two bodies from"
    );
    physics
        .heartbeat(CS_CHUNK_STEP)
        .expect("the worker takes the heartbeat");
    let welded = physics
        .scene_prim_state(fall_child)
        .expect("read")
        .expect("the child is in the scene");
    assert!(
        welded.welded && !welded.body,
        "the drain did not weld the pair into its root's compound, so it still holds two \
         of the three slots and the stage below cannot place the struck pair beside it"
    );
    assert!(
        scene
            .objects
            .set_text(anvil_a, Some("Anvil".to_owned()), None)
            && scene
                .objects
                .set_text(anvil_b, Some("Anvil".to_owned()), None),
        "the edits that mark the struck pair for the sync"
    );
    sync_prim_bodies(&physics, &mut scene, false);
    assert_eq!(
        scene.physics_placed.len(),
        3,
        "the struck pair is not placed beside the faller"
    );
    for root in roots {
        assert!(
            !cs_gate(&scene, root),
            "a soundless part is subscribed by the store's `hassound` alone, whose first \
             conjunct is `collision_sound_type >= 0`, so the pass below has nothing to move"
        );
    }

    // One word per root, and 5425-5429's merge carries the faller's to both of
    // its members: four entries for the pass against three body slots.
    for item in [fall_item, anvil_a_item, anvil_b_item] {
        runtime.mark(SessionId::Item(item), 0);
        runtime.publish_subscription(SessionId::Item(item), cs_bit(ObjectEvent::CollisionStart));
    }

    // Park the worker and fill its request queue. The hold opens on `release`
    // below and nothing else opens it, so a path that ends the test before that
    // send leaves the worker parked until `Physics`'s drop sets `stopping`, which
    // is the one way out of the hold without a token.
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    physics
        .hold_worker(entered_tx, release_rx)
        .expect("the parked heartbeat reaches the worker");
    entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the worker is inside the held heartbeat");
    // A local the scene holds no part for, so each queued job is a query that
    // answers a miss: `sit_part` returns `None` and nothing is dispatched at the
    // faller or the struck pair. The queue is what is under test here and not the
    // cast, and a fill that moved the bodies the delivery below reads would
    // witness a rig of its own.
    let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
    for _ in 0..REQUEST_QUEUE {
        waiting.push(physics.sit_ray_post(
            CS_SIT_LOCAL,
            CS_FALL_AT,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
        ));
    }
    let queued = waiting.len();
    let probe = physics.sit_ray_post(CS_SIT_LOCAL, CS_FALL_AT, [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]);
    assert!(
        matches!(probe.try_recv(), Ok(Err(Refusal::Full))),
        "the request queue took all {queued} posts and the one past them was not refused, \
         so the pass below is answered by a worker with room and this case witnesses \
         nothing of a refusal"
    );

    // The ordinary frame handoff, with the queue full. This is the pass the review
    // measured and the one whose error arm holds the gate back.
    hand_to_physics(&physics, &mut scene);

    // FIX 2's half still holds, and it is what makes the retry below possible:
    // the record keeps the gate the worker holds, so the re-derivation sees the
    // same move instead of a root already carrying the answer.
    for root in roots {
        assert!(
            !cs_gate(&scene, root),
            "the live worker refused the batch and the record claims the gate anyway, so \
             the retry below re-derives no move and this case is vacuous"
        );
    }
    assert_eq!(
        scene
            .physics_placed
            .values()
            .map(|prims| prims.len())
            .sum::<usize>(),
        4,
        "the refused pass took a bodies' claim with it: the sit route reads this record \
         as the pin reads `PhysActor != null` and only the gate is the worker's to answer for"
    );

    // The hold opens and the queue drains. Every answer is a job the worker took,
    // so an empty queue here is the capacity the FIX retries against and not a
    // guess at it.
    release_tx.send(()).expect("the hold opens");
    let mut pending = queued;
    let drained = Instant::now() + Duration::from_secs(30);
    while pending > 0 {
        for receiver in &mut waiting {
            if receiver.try_recv().is_ok() {
                pending -= 1;
            }
        }
        assert!(
            Instant::now() < drained,
            "{pending} of the {queued} queued sit rays were never answered once the hold \
             opened, so the worker is not serving the request queue again and the retry \
             below would be refused for a reason this case does not name"
        );
        if pending > 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // One ordinary frame handoff after the capacity came back. On the tree the
    // review read this is where the subscription is lost: both marks the pass
    // lives on were spent by the refused one, so nothing marks the root, the sync
    // returns at its empty-marks test and the gate never goes to the worker.
    hand_to_physics(&physics, &mut scene);
    for root in roots {
        assert!(
            cs_gate(&scene, root),
            "the queue had room again and the refused gate was still not sent, so a \
             temporary refusal costs the subscription for the life of the region: the \
             word that raised the refresh and the marks the sync took were both spent \
             by the refused pass, and with the script in the same state no later frame \
             raises either"
        );
    }

    // The consequence the review measured, and the reason the record's honesty was
    // not enough on its own: the faller reaches the struck pair and the pair is
    // told.
    let struck = [anvil_a, anvil_b];
    let faller_z = || {
        physics
            .scene_prim_state(fall_root)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let mut deliveries = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    let mut reported = 0usize;
    let deadline = Instant::now() + CS_WAIT;
    let mut beats = 0u32;
    while seen.is_empty() {
        assert!(
            Instant::now() < deadline && beats < CS_CHUNK_BEATS,
            "the struck pair was told of nothing in {beats} heartbeats of \
             {CS_CHUNK_STEP:.3} s and the worker reported {reported} deliveries in all, \
             none of them against it, with the faller at {} m against a placement of {} \
             m: the gate went to the worker on a later frame and the contact still made \
             no delivery, so the subscription the retry wrote is not the one the \
             contact callback reads",
            faller_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
            CS_FALL_AT[2]
        );
        physics
            .heartbeat(CS_CHUNK_STEP)
            .expect("the worker takes the heartbeat");
        beats += 1;
        deliveries.clear();
        physics.collision_deliveries(&mut deliveries);
        reported += deliveries.len();
        for delivery in &deliveries {
            if struck.contains(&delivery.prim) && !seen.contains(&delivery.prim) {
                seen.push(delivery.prim);
            }
        }
    }
}

/// A gate the worker applied for one part of a root and refused for another is
/// resent when the script's word comes back, and the record says what the worker
/// holds **part by part** and not root by root.
///
/// Q932 review FIX. The review's measurement, in its own words: four subscribed
/// parts over three slots, "the first unsubscribe chunk disabled two solo prims
/// and the welded linkset's root", the request queue filled before the child's
/// chunk, "then drained the queue and restored the root script's collision
/// handler. After four ordinary frame handoffs the frame reported the root
/// subscribed, but the worker's own root gate still read false." The record the
/// pass left behind was the one `sync_prim_bodies` writes for a root the worker
/// refused — the new descriptor with **every** part's gate put back — while the
/// worker had in fact taken the new gate for the parts whose chunk it answered.
/// A script word that returned to its previous value then met the equality test
/// at the top of that loop, found the record and the descriptors the same, and
/// skipped the root: the part the worker had moved was never sent again, and the
/// linkset's body was told of no continuing pair for the life of the region.
///
/// The pin has no such test. `SceneObjectGroup.aggregateScriptEvents`
/// (`SceneObjectGroup.cs` 3118-3125 at Pin10 `7dbaf74dd6`) walks **every** part
/// of the group when the root's masked events change and calls
/// `UpdatePhysicsSubscribedEvents` on each, and that method
/// (`SceneObjectPart.cs` 5415-5449) subtracts the handler before it adds it and
/// re-derives the gate from `hassound || CombinedEvents != 0` (5439) every time.
/// Nothing there is skipped for standing at the value asked for, so what the
/// frame's record has to carry is what the worker holds, and the unit of that
/// claim is the part.
///
/// **How the partial is forced, and why this arm of it.** A refusal has two
/// routes and only one of them can be made deterministic from outside. The
/// request queue's `Refusal::Full` refuses every chunk of a pass, because the
/// pass posts them one after another into a queue nothing drains while it does
/// so — and a chunk that *is* posted blocks its caller until the worker answers
/// it (`Physics::with_scene`'s `rx.recv()`), so a queue with room for the first
/// chunk and not for the second cannot be built without a worker that answers one
/// job and then stops, which `hold_worker` does not offer. The seam's own
/// admission bound cannot split a pass either: the frame chunks at
/// `contact_event_batch_cap`, which is the same `box_slots()` figure
/// `admit_contact_batch` measures against, so a chunk the frame builds is a
/// chunk the bound takes.
///
/// The other route is a short answer, and it is the one this rig uses: an entry
/// naming a local the scene holds neither as a part nor as a welded child is not
/// counted, so `Ok(found) < count` means the setter ran over every entry and
/// applied the ones the worker holds and not the ones it does not. **One chunk,
/// some entries applied and some refused** — the partial the review names, reached
/// through the entry rather than the chunk. The local the worker does not hold is
/// made by the route Q199a documents and `run.rs`'s placement error arm keeps: a
/// sync a *live* worker refused leaves the record's claims standing, because the
/// worker may still hold the bodies an earlier sync placed under those locals.
/// The part below is placed while the queue is full, so the record claims a body
/// the worker never got, and the assertion after the drain reads that back from
/// the worker rather than taking the frame's word for it.
///
/// **The witness is the delivery and not the record**, for the reason FIX 2's
/// chunking case gives: `JoltScene.IsSubscribedPrim` (`JoltScene.cs` 3428-3429 at
/// Pin9 `41f18f983b`) asks the struck part's own `SubscribedEvents()`, the tracker
/// adds a collider only for a side that resolves to a subscribed prim
/// (`collision.rs` 396-401), and a delivery therefore exists only where the
/// worker's own copy of the gate stands up. The record's half is asserted first
/// and is the cheaper of the two: after the partial pass it must read the gate
/// the worker took, and on the tree the review read it reads the gate the worker
/// was placed with.
#[test]
fn a_gate_applied_for_part_of_a_root_is_resent_when_the_word_comes_back() {
    let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
    let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let struck_item = cs_item(CS_STUCK_UUID);
    let unheld_item = cs_item(CS_UNHELD_UUID);
    // The dropper carries no item: a part with a script and no published word
    // stands at the same zero mask as one with no script, and giving it none at
    // all takes away the one way its gate could move while the case below moves
    // the other two.
    let mut scene = object_scene(
        vec![
            cs_weld(&[CS_DROPPED_UUID], CS_FALL_AT, true, &[None]),
            cs_weld(&[CS_STUCK_UUID], CS_STUCK_AT, false, &[Some(struck_item)]),
            cs_weld(&[CS_UNHELD_UUID], CS_UNHELD_AT, false, &[Some(unheld_item)]),
        ],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let local = |uuid: u128| {
        scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(uuid))
            .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"))
    };
    let struck = local(CS_STUCK_UUID);
    let unheld = local(CS_UNHELD_UUID);
    let dropper = local(CS_DROPPED_UUID);

    // ── The struck part, placed and subscribed ───────────────────────────────
    assert!(
        scene.physics_placed.is_empty(),
        "a hand-built scene arrives with its roots already marked for the sync, so this \
         stage places the whole region and the rig measures a body table it never meant \
         to fill"
    );
    assert!(
        scene
            .objects
            .set_text(struck, Some("Struck".to_owned()), None),
        "the edit that marks the struck part for the sync"
    );
    sync_prim_bodies(&physics, &mut scene, false);
    assert!(
        physics
            .scene_prim_state(struck)
            .expect("the read")
            .is_some(),
        "the struck part is not in the worker's scene, so the gate below has no body to \
         move and no actor for the contact to be gated on"
    );
    assert!(
        !cs_gate(&scene, struck),
        "a soundless part is subscribed by the store's `hassound` alone, whose first \
         conjunct is `collision_sound_type >= 0`, so the pass below has nothing to move"
    );

    // The word rises and the gate is answered whole: one entry, one chunk, and
    // the record and the worker both stand at the gate the script asked for. This
    // is the state the review's rig was in before it unsubscribed.
    runtime.mark(SessionId::Item(struck_item), 0);
    runtime.publish_subscription(
        SessionId::Item(struck_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        cs_gate(&scene, struck),
        "the struck part's word did not reach the worker on an ordinary pass, so the \
         unsubscribe below has nothing to take away"
    );

    // ── Park the worker and fill its request queue ───────────────────────────
    // The same hold and the same fill the whole-batch refusal case uses, and for
    // the same reason: the queue is what refuses the placement below, and a fill
    // that dispatched at a real part would move the bodies the delivery at the
    // end reads.
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    physics
        .hold_worker(entered_tx, release_rx)
        .expect("the parked heartbeat reaches the worker");
    entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the worker is inside the held heartbeat");
    let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
    for _ in 0..REQUEST_QUEUE {
        waiting.push(physics.sit_ray_post(
            CS_SIT_LOCAL,
            CS_FALL_AT,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
        ));
    }
    let queued = waiting.len();
    let probe = physics.sit_ray_post(CS_SIT_LOCAL, CS_FALL_AT, [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]);
    assert!(
        matches!(probe.try_recv(), Ok(Err(Refusal::Full))),
        "the request queue took all {queued} posts and the one past them was not refused, \
         so the placement below is answered and this case witnesses a claim the worker \
         does hold"
    );

    // ── A placement the live worker refuses, and the claim that stays ────────
    assert!(
        scene
            .objects
            .set_text(unheld, Some("Unheld".to_owned()), None),
        "the edit that marks the part for the sync the full queue refuses"
    );
    hand_to_physics(&physics, &mut scene);

    // The hold opens and the queue drains. Every answer is a job the worker took,
    // so an empty queue here is the capacity the pass below is answered against.
    release_tx.send(()).expect("the hold opens");
    let mut pending = queued;
    let drained = Instant::now() + Duration::from_secs(30);
    while pending > 0 {
        for receiver in &mut waiting {
            if receiver.try_recv().is_ok() {
                pending -= 1;
            }
        }
        assert!(
            Instant::now() < drained,
            "{pending} of the {queued} queued sit rays were never answered once the hold \
             opened, so the worker is not serving the request queue again and the pass \
             below would be refused for a reason this case does not name"
        );
        if pending > 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // The claim stayed and the body never came: the record names a part the
    // worker does not hold, which is the entry that answers none below. Read
    // back from the worker and not from the frame, because the frame's own record
    // is what is in question.
    assert!(
        scene.physics_placed.contains_key(&unheld),
        "the refused placement took the claim back, so no entry below names a local the \
         scene does not hold and the chunk is answered whole"
    );
    assert!(
        physics
            .scene_prim_state(unheld)
            .expect("the read")
            .is_none(),
        "the worker holds a body for the part the refused placement claimed, so the \
         chunk below is answered whole and this case witnesses nothing"
    );

    // ── The two words move, and the chunk is applied for one and not the other ─
    runtime.publish_subscription(SessionId::Item(struck_item), 0);
    runtime.mark(SessionId::Item(unheld_item), 0);
    runtime.publish_subscription(
        SessionId::Item(unheld_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    hand_to_physics(&physics, &mut scene);

    // The struck part's entry was applied — the setter ran over it and the worker
    // holds its body — so the record now says the gate the worker holds. The
    // unheld part's entry answered none, so its record keeps the gate it was
    // placed with, as FIX 2 and FIX 3 left it.
    assert!(
        !cs_gate(&scene, struck),
        "the partial pass left the record at the gate the struck part was placed with \
         while the worker took the new one, which is the review's defect: the word \
         below comes back to that same value, the equality test at the top of \
         `sync_prim_bodies` skips the root against the record, and the part the worker \
         moved is never sent again"
    );
    assert!(
        !cs_gate(&scene, unheld),
        "a part the worker does not hold had its record written with a gate nobody took"
    );

    // ── The word comes back ──────────────────────────────────────────────────
    runtime.publish_subscription(
        SessionId::Item(struck_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    // Four ordinary frame handoffs, as the review's own count.
    for _ in 0..4 {
        hand_to_physics(&physics, &mut scene);
    }
    assert!(
        cs_gate(&scene, struck),
        "the restored word did not reach the record on an ordinary handoff"
    );

    // ── The dropper falls on the struck part, and the struck part is told ────
    assert!(
        scene
            .objects
            .set_text(dropper, Some("Dropper".to_owned()), None),
        "the edit that marks the dropper for the sync"
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        physics
            .scene_prim_state(dropper)
            .expect("the read")
            .is_some(),
        "the dropper is not in the worker's scene, so the contact below never happens \
         and the case would pass on a rig that reported nothing at all"
    );

    let struck_z = || {
        physics
            .scene_prim_state(struck)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let dropper_z = || {
        physics
            .scene_prim_state(dropper)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let mut deliveries = Vec::new();
    let mut seen = false;
    let mut reported = 0usize;
    let deadline = Instant::now() + CS_WAIT;
    let mut beats = 0u32;
    while !seen {
        assert!(
            Instant::now() < deadline && beats < CS_CHUNK_BEATS,
            "the struck part was told of nothing in {beats} heartbeats of \
             {CS_CHUNK_STEP:.3} s and the worker reported {reported} deliveries in all, \
             none of them against it, with the dropper at {} m and the struck part at {} \
             m: the restored word reached the frame's record and not the worker, so the \
             part's own subscription is still the one the partial pass left it with",
            dropper_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
            struck_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
        );
        physics
            .heartbeat(CS_CHUNK_STEP)
            .expect("the worker takes the heartbeat");
        beats += 1;
        deliveries.clear();
        physics.collision_deliveries(&mut deliveries);
        reported += deliveries.len();
        seen = deliveries.iter().any(|delivery| delivery.prim == struck);
    }
}

// How many times the refused-read rig below runs before the case gives up on the
// refusal it needs. The refusal is a race between the filler thread's next post
// and the frame's wake on the batch's answer, and the filler does not take it
// every time. Measured on this tip over 180 runs the filler won it on the first
// attempt 80 times, the mean was 4.3 attempts, the median 3 and the most 27, and
// the whole-refusal door never once; a bound of twelve failed 6 of the 90 runs
// measured beside those under the record-only verdict, every one on this constant
// and none on the delivery, and it would fail 5 of these 180, which is the figure
// that retires it. Ninety-six is 3.5 times the worst of the 180 and not a multiple
// of it, and a run in which every attempt loses costs under four seconds.
const CS_RIG_ATTEMPTS: usize = 96;

/// A confirmation read the request queue refuses leaves the gate the worker
/// **may** have taken in the batch the read ran over, and the part whose write
/// landed is sent again when the script's word comes back.
///
/// Q932 review FIX 5, over the rig beside this one and with the review's own
/// measure of it: the queue filled "between the short batch and its confirmation
/// read", "the worker applied one of two writes and the read returned
/// `Refused(Full)`. I drained the queue and restored the handler. After four
/// ordinary handoffs the frame reported the struck prim subscribed. The falling
/// prim landed on it, and the worker reported zero deliveries over 120
/// heartbeats."
///
/// **Why a refused read is worse than a refused batch.** FIX 4 made the record
/// answer per part, and the read is what tells it which parts those were:
/// `scene_prim_states` answers a local the scene does not hold with `None`, and
/// a local it answers `Some` for is one the setter wrote. A refused read answers
/// nothing, so the blend at the end of the pass writes the gate the worker was
/// **placed** with for every part of the batch — the struck part's included,
/// though the worker took its write. That is the record FIX 3 and FIX 4 each
/// corrected, and it is wrong in the one way the next pass's diff cannot see: a
/// script whose word returns to its previous value puts the descriptor back at
/// the gate the record holds, the equality test at the top of `sync_prim_bodies`
/// finds the two the same and skips the root, and the part the worker moved is
/// never sent again. `JoltScene.IsSubscribedPrim` (`JoltScene.cs` 3428-3429 at
/// Pin9 `41f18f983b`) asks the struck part's own `SubscribedEvents()`
/// (`JoltPrim.cs` 2296), and the tracker adds a collider only for a side that
/// resolves to a subscribed prim (`collision.rs` 396-401), so the worker reports
/// no delivery for a contact it did see. The pin has no such test:
/// `SceneObjectGroup.aggregateScriptEvents` (3118-3125 at Pin10 `7dbaf74dd6`)
/// walks **every** part when the root's masked events change and
/// `SceneObjectPart.UpdatePhysicsSubscribedEvents` (5415-5449) re-derives and
/// re-applies each one, subtracting the handler before it adds it and skipping
/// nothing for standing at the value asked for (5439).
///
/// **The fix keeps the uncertainty and the retry spends it.** A refused read
/// leaves every local of the batch in `Scene::physics_gate_uncertain`, and a root
/// with an uncertain part joins the diff whether or not its descriptors differ,
/// carrying the gate the descriptor asks for **now**. A local leaves the set when
/// the worker confirms the write and when its root is re-placed, since the
/// recreate hands the worker the descriptor's gate. The set is bounded by the
/// placed record for the reason FIX 3's mark gives, adds no bound of its own, and
/// no limit id goes with it.
///
/// **How the rig refuses one read and no other post.** The batch's post and the
/// read's are twenty lines apart inside one call, and `Physics::with_scene`
/// **blocks** between them, so the queue has to be brought to the bound by a
/// thread while the call waits. The worker is parked across the whole stage, the
/// filler takes the queue to `REQUEST_QUEUE - 1` and then opens the hold, and
/// from there it spins on the refusals: a post that did not reach the worker
/// answers on its receiver at once and holds no record, so a spin costs nothing
/// but the attempts.
///
/// **The fill stops one short of the bound, and that is the whole rig.** The
/// batch has to be posted **and answered** for the short arm to run at all, so a
/// queue already at the bound when the batch posts refuses it whole: no setter
/// runs, no gate moves, the read is never reached, and the record keeps the gate
/// the batch was placed with for a reason that has nothing to do with a refused
/// read. One slot short leaves the batch's post somewhere to go. The spin is what
/// refuses the read — the batch's take leaves the queue one short again, and the
/// filler is mid-loop for that slot while this thread is a couple of microseconds
/// from waking on the answer.
///
/// **And the slot keeps the rig from deadlocking, which is the same fact one
/// stage harder.** Filled to the bound with the hold still opened inside the
/// filler, the batch's post takes the last slot, the filler's own count never
/// reaches its mark, the hold never opens and the worker stays inside the held
/// heartbeat: this thread blocks in `Physics::with_scene` on an answer nobody will
/// send, and the filler spins on refusals forever. Measured rather than reasoned —
/// one attempt, 99% of a core on the filler's thread and `futex_do_wait` on this
/// one, nine minutes of it, ended by a kill and not by the test. The fill at
/// `REQUEST_QUEUE - 1` opens the hold before the batch posts, so the batch's post
/// is the slot the hold was left for.
///
/// **Which is why the rig runs up to `CS_RIG_ATTEMPTS` times.** The two are that
/// close and the filler does not take it every time — 80 of the 180 runs measured
/// on this tip won it on the first attempt, the mean was 4.3 attempts, the median
/// 3 and the most 27, which is the figure the bound is 3.5 times over and not a
/// multiple of. The verdict is the record's own reading and not an assertion that
/// reddens: the struck part at the gate it was **placed** with and the part the
/// worker does not hold at the gate
/// the script last published for it is a refused read, and the struck part at
/// `false` — the gate the script asked for, vouched from a read that answered —
/// is the accepted case the rig beside this one witnesses. A lost race runs the
/// rig again; a rig that never refuses runs out of attempts and fails naming both
/// readings.
///
/// **And the record's two readings are not the refused read's alone.** A batch the
/// queue refuses **whole** leaves the same two, because nothing ran in it: the
/// blend writes the gate both parts were placed with, and the worker's own gate
/// for the struck part is the one it already held, so the delivery at the end
/// passes either way. A rig that read only the record therefore passes with the
/// FIX reverted on every attempt the fill won — measured four runs out of four on
/// the unfixed tree with the queue filled to the bound before the pass, each
/// breaking at the first attempt and each finishing in 0.07 s. What separates the
/// two doors is the struck part standing in `Scene::physics_gate_uncertain`: the
/// refused read is the only arm that puts a local there, and the `retain` in the
/// pass takes a vouched one back out. An attempt that left the record there through
/// the whole refusal is counted and the rig runs again, and the count is what
/// shows a round that stops relying on the slot — which at the fill above never
/// won once in 60 runs.
///
/// **The filler holds a `PhysicsHandle` and not a `&Physics`.** `Physics` is
/// `Send` and not `Sync`, because it carries the delivery receiver, so two
/// threads each holding a `&Physics` would want `Physics: Sync`. The handle is
/// the request side alone and posts to the same queue against the same bound.
///
/// **The delivery is the review's measure and not a restatement of it.** No gate
/// field is readable from the worker — `SceneCounts`, `SceneBodyState` and
/// `PrimBodyState` carry none — so the worker's own subscription is observable
/// only through a contact it reports, and the falling prim is the only witness
/// there is.
#[test]
fn a_refused_confirmation_read_resent_the_gate_the_worker_may_have_taken() {
    // The rig below drives a race that is not this test's to win. The batch's
    // post and the read's are twenty lines apart inside one call, and between
    // them the worker answers the batch and this thread wakes on the answer, so
    // the filler's next post and the read's post are a couple of microseconds
    // apart and which lands first is the machine's. The rig therefore runs until
    // the read is refused, `CS_RIG_ATTEMPTS` times at most, and each attempt
    // takes a fresh worker and a fresh script thread: the attempt that answers
    // leaves the record vouched, the gate standing where the script asked for it,
    // and both words where the rig's middle stage put them.
    //
    // The bound is the rig's own health check and not a tolerance. A run in which
    // the read answered every time fails on it rather than witnessing the
    // accepted read the rig above witnesses, and the failure names both readings.
    //
    // The script thread comes out of the loop with the rest, and that is load
    // bearing rather than tidiness. `ScriptThread`'s drop submits `Command::Stop`,
    // and the thread runs `SharedRuntime::clear` on its way out, which drops every
    // mark and with it every published word. A thread dropped when the loop ends
    // takes the struck part's word with it, so the word the stages below restore
    // publishes against a mark that no longer stands, the derivation reads zero,
    // and the case measures a script that stopped rather than one whose word came
    // back. The leading underscore is the point: nothing reads the binding, the
    // binding is what keeps the thread alive. The stages inside the loop run
    // against the attempt's own thread either way, since each attempt makes a
    // fresh pair and the previous one goes at the end of its iteration.
    let mut attempt = 0usize;
    // How many of the attempts left the record at the two readings the verdict
    // reads without having refused a confirmation read, which is the door a batch
    // refused whole takes as well. Counted rather than asserted so the bound's
    // message can name which of the two the attempts lost.
    let mut whole_refused = 0usize;
    let (mut scene, physics, _thread, runtime, struck, dropper, struck_item) = loop {
        attempt += 1;
        let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
        let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
        let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
        physics
            .set_scene_terrain(&cells)
            .expect("the terrain is laid");

        let thread = ScriptThread::start().expect("the script thread starts");
        let runtime = thread.shared_runtime();
        let struck_item = cs_item(CS_STUCK_UUID);
        let unheld_item = cs_item(CS_UNHELD_UUID);
        // The dropper carries no item, as the rig beside this one gives it: a part
        // with a script and no published word stands at the same zero mask as one
        // with no script, and giving it none at all takes away the one way its gate
        // could move while the case below moves the other two.
        let mut scene = object_scene(
            vec![
                cs_weld(&[CS_DROPPED_UUID], CS_FALL_AT, true, &[None]),
                cs_weld(&[CS_STUCK_UUID], CS_STUCK_AT, false, &[Some(struck_item)]),
                cs_weld(&[CS_UNHELD_UUID], CS_UNHELD_AT, false, &[Some(unheld_item)]),
            ],
            crate::culling::settings(false, false, 5000.0, 32.0),
        );
        scene.script_runtime = Some(Arc::clone(&runtime));
        let local = |uuid: u128| {
            scene
                .objects
                .local_id_of_uuid(Uuid::from_u128(uuid))
                .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"))
        };
        let struck = local(CS_STUCK_UUID);
        let unheld = local(CS_UNHELD_UUID);
        let dropper = local(CS_DROPPED_UUID);

        // ── The struck part, placed and subscribed ───────────────────────────────
        assert!(
            scene.physics_placed.is_empty(),
            "a hand-built scene arrives with its roots already marked for the sync, so this \
         stage places the whole region and the rig measures a body table it never meant \
         to fill"
        );
        assert!(
            scene
                .objects
                .set_text(struck, Some("Struck".to_owned()), None),
            "the edit that marks the struck part for the sync"
        );
        sync_prim_bodies(&physics, &mut scene, false);
        assert!(
            physics
                .scene_prim_state(struck)
                .expect("the read")
                .is_some(),
            "the struck part is not in the worker's scene, so the gate below has no body to \
         move and no actor for the contact to be gated on"
        );
        assert!(
            !cs_gate(&scene, struck),
            "a soundless part is subscribed by the store's `hassound` alone, whose first \
         conjunct is `collision_sound_type >= 0`, so the pass below has nothing to move"
        );

        // The word rises and the gate is answered whole: one entry, one chunk, and
        // the record and the worker both stand at the gate the script asked for. This
        // is the gate the refused read below has to leave the record standing at.
        runtime.mark(SessionId::Item(struck_item), 0);
        runtime.publish_subscription(
            SessionId::Item(struck_item),
            cs_bit(ObjectEvent::CollisionStart),
        );
        hand_to_physics(&physics, &mut scene);
        assert!(
            cs_gate(&scene, struck),
            "the struck part's word did not reach the worker on an ordinary pass, so the \
         unsubscribe below has nothing to take away"
        );

        // ── Park the worker and fill its request queue ───────────────────────────
        // The same hold and the same fill the two rigs above use, and for the same
        // reason: the queue is what refuses the placement below, and a fill that
        // dispatched at a real part would move the bodies the delivery at the end
        // reads.
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        physics
            .hold_worker(entered_tx, release_rx)
            .expect("the parked heartbeat reaches the worker");
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the worker is inside the held heartbeat");
        let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
        for _ in 0..REQUEST_QUEUE {
            waiting.push(physics.sit_ray_post(
                CS_SIT_LOCAL,
                CS_FALL_AT,
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
            ));
        }
        let queued = waiting.len();
        let probe =
            physics.sit_ray_post(CS_SIT_LOCAL, CS_FALL_AT, [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]);
        assert!(
            matches!(probe.try_recv(), Ok(Err(Refusal::Full))),
            "the request queue took all {queued} posts and the one past them was not refused, \
         so the placement below is answered and this case witnesses a claim the worker \
         does hold"
        );

        // ── A placement the live worker refuses, and the claim that stays ────────
        assert!(
            scene
                .objects
                .set_text(unheld, Some("Unheld".to_owned()), None),
            "the edit that marks the part for the sync the full queue refuses"
        );
        hand_to_physics(&physics, &mut scene);

        // The hold opens and the queue drains. Every answer is a job the worker took,
        // so an empty queue here is the capacity the pass below is answered against.
        release_tx.send(()).expect("the hold opens");
        let mut pending = queued;
        let drained = Instant::now() + Duration::from_secs(30);
        while pending > 0 {
            for receiver in &mut waiting {
                if receiver.try_recv().is_ok() {
                    pending -= 1;
                }
            }
            assert!(
                Instant::now() < drained,
                "{pending} of the {queued} queued sit rays were never answered once the hold \
             opened, so the worker is not serving the request queue again and the pass \
             below would be refused for a reason this case does not name"
            );
            if pending > 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        // The claim stayed and the body never came: the record names a part the
        // worker does not hold, which is the entry that answers none below and makes
        // the batch short.
        assert!(
            scene.physics_placed.contains_key(&unheld),
            "the refused placement took the claim back, so no entry below names a local the \
         scene does not hold and the chunk is answered whole"
        );
        assert!(
            physics
                .scene_prim_state(unheld)
                .expect("the read")
                .is_none(),
            "the worker holds a body for the part the refused placement claimed, so the \
         chunk below is answered whole and this case witnesses nothing"
        );

        // ── The two words move, and the queue is filled under the pass ───────────
        runtime.publish_subscription(SessionId::Item(struck_item), 0);
        runtime.mark(SessionId::Item(unheld_item), 0);
        runtime.publish_subscription(
            SessionId::Item(unheld_item),
            cs_bit(ObjectEvent::CollisionStart),
        );

        // The second park, and the reason is the queue's: the pass below posts its
        // batch and blocks on the answer, so the fill that refuses the read has to
        // land while a thread is waiting, and a worker that is serving cannot be
        // made to refuse anything. The queue is empty going in — every ray above was
        // answered, and the placement pass the refused `set_text` ran had its own
        // posts refused by the full queue and so never entered it.
        let (entered2_tx, entered2_rx) = mpsc::channel();
        let (release2_tx, release2_rx) = mpsc::channel();
        physics
            .hold_worker(entered2_tx, release2_rx)
            .expect("the parked heartbeat reaches the worker");
        entered2_rx
            .recv_timeout(CS_WAIT)
            .expect("the worker is inside the held heartbeat");

        // The shareable handle, because the fill is a thread of its own and the pass
        // below runs on this one: `Physics` is `Send` and not `Sync`, so two
        // `&Physics` on two threads would want `Physics: Sync`, and the handle is
        // the request side alone.
        let handle = physics.handle();
        let stop = AtomicBool::new(false);
        let stop_flag = &stop;
        let mut waiting = std::thread::scope(|scope| {
            // The filler. It fills the queue to one slot short of the bound, opens
            // the hold, and then spins on the refusals: a post that did not reach the
            // worker answers on its receiver at once and holds no record, so a spin
            // costs nothing but the attempts, and every slot the worker frees is
            // offered again before the read can be posted into it.
            //
            // The order of the three is the whole rig. The fill comes first and
            // stops one short of the bound, so the batch below posts into the last
            // slot and is **accepted** — a queue already at the bound refuses the
            // batch whole, no setter runs and the read is never reached. The hold
            // opens after the fill, so the batch meets a queue with room and the
            // worker meets one that is about to be full. The spin is what refuses the
            // read: the batch's post and the read's are twenty lines apart inside one
            // call, `Physics::with_scene` blocks between them, and the queue has to
            // hold the bound by the time the worker answers the batch. It does,
            // because the fill's own posts keep the queue at the bound while the
            // worker serves it, and the batch's take leaves one slot free for the
            // filler's next post to take — a post the filler is mid-loop for, and
            // this thread is several microseconds away from waking on the answer.
            //
            // The rays are the fill because a sit ray is a request-queue post that
            // answers on its own receiver, and `CS_SIT_LOCAL` is a local the scene
            // holds no body for, so the worker answers a miss and moves no body the
            // delivery at the end reads.
            //
            // The check inside the loop has to tell four outcomes apart and not
            // two, because `try_recv` takes the answer with it. A post the worker
            // has already taken and served answers `Ok(Ok(_))` **at the check**,
            // and pushing that receiver hands the drain below a receiver with no
            // answer in it. The drain breaks at the first receiver that is not
            // ready, so the case fails on its own health check and the pending
            // count it names is everything from that receiver onward: **1 of the
            // 418** is one eaten receiver out of 417 real ones, and 795 of the
            // 2503 is the same fact further in. Release reproduces it at 21 runs
            // in 300 and debug at 0 in 400 of the same case, which is why four
            // rounds of debug runs never reddened on it and the check chain's
            // release leg did. Only the first arm occupies a slot, so the hold
            // still opens at one slot short of the bound and the race the rig is
            // built to win is untouched.
            //
            // The guard is a guard and not a store after the call because the
            // filler's only exit is the flag and the scope joins it: a panic inside
            // `hand_to_physics` below — a dead worker makes `Physics::with_scene`'s
            // answer recv fail, and the call carries `.expect`s of its own —
            // unwinds past any store and leaves the filler spinning on refusals
            // for the life of the process, with the join then blocking on it. The
            // block under the spawn is what puts that store **before** the join,
            // since the filler has to see the flag to end and a guard left to the
            // end of the closure would drop after it.
            struct FillStop<'a>(&'a AtomicBool);
            impl Drop for FillStop<'_> {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::Release);
                }
            }
            let filler = scope.spawn(move || {
                let mut waiting = Vec::new();
                let mut opened = false;
                while !stop_flag.load(Ordering::Acquire) {
                    let receiver = handle.sit_ray_post(
                        CS_SIT_LOCAL,
                        CS_FALL_AT,
                        [0.0, 0.0, 1.0],
                        [0.0, 0.0, 0.0],
                    );
                    match receiver.try_recv() {
                        // Nothing buffered: the post took a slot and its answer is
                        // coming. This is the only arm a fill is counted by.
                        Err(mpsc::TryRecvError::Empty) => waiting.push(receiver),
                        // Refused: the post never entered the queue and answers on
                        // its own receiver at once, holding no record. Once the
                        // queue is at the bound this is what the spin is made of.
                        Ok(Err(_)) => {}
                        // Accepted and already served: the worker took the post and
                        // answered it between the post and this check, so the answer
                        // came with the check and the slot is free again. Pushing it
                        // would give the drain a receiver with nothing in it.
                        Ok(Ok(_)) => {}
                        // The worker's thread is gone and no answer can come. There
                        // is nothing to push and nothing to count, and the drain
                        // below would wait out its deadline for it.
                        Err(mpsc::TryRecvError::Disconnected) => {}
                    }
                    if !opened && waiting.len() >= REQUEST_QUEUE - 1 {
                        opened = true;
                        let _ = release2_tx.send(());
                    }
                }
                waiting
            });
            // The pass, on this thread: it posts the batch, blocks inside
            // `Physics::with_scene` on the answer, and posts the read.
            {
                let _stop = FillStop(stop_flag);
                hand_to_physics(&physics, &mut scene);
            }
            filler.join().expect("the filler thread")
        });
        let total = waiting.len();
        assert!(
            total >= REQUEST_QUEUE - 1,
            "the filler took only {total} posts, so the queue was never at the bound when \
         the pass below ran and the read was not refused for the reason this case names"
        );
        // The queue has to be empty again before the four handoffs below, or their
        // batches are refused for a reason this case does not name. The answers come
        // in the order the posts went in, so the scan runs forward from a cursor and
        // not from the front every time.
        let mut pending = total;
        let mut cursor = 0usize;
        let drained = Instant::now() + Duration::from_secs(30);
        while pending > 0 {
            for receiver in &mut waiting[cursor..] {
                if receiver.try_recv().is_ok() {
                    cursor += 1;
                    pending -= 1;
                } else {
                    break;
                }
            }
            assert!(
                Instant::now() < drained,
                "{pending} of the {total} sit rays the filler queued were never answered once \
             the pass finished, so the worker is not serving the request queue again and \
             the four handoffs below would be refused for a reason this case does not name"
            );
            if pending > 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        // ── The record the refused read left, and the attempt's verdict ──────────
        // The struck part's entry was applied — the setter ran over it and the worker
        // holds its body — and the read that would have said so was refused, so the
        // blend wrote the gate the part was placed with and nothing else moved. The
        // two readings together are what the attempt witnessed: the struck part is at
        // the gate it was **placed** with, and the part the worker does not hold is at
        // the gate the script last published for it. A read that answered vouches the
        // struck part and the record takes the gate the script asked for — `false`
        // here, which is the accepted case the rig above asserts — and the rig runs
        // again. The unheld part is the other half of the witness: a record written
        // with a gate nobody took would mean the refused read confirmed a write for a
        // local the scene does not hold, which no arm of the setter does.
        //
        // **And those two readings are not the refused read's alone.** A batch the
        // queue refuses **whole** answers before the first setter runs, so no local is
        // vouched, no gate moves and the blend writes the gate both parts were placed
        // with — the same two values, from an `Err` arm twenty lines above the one
        // that is the case's subject. The delivery at the end passes under it either
        // way, because the worker's own gate for the struck part is the one it already
        // held and the part is subscribed throughout, so a case that read only the
        // record would pass with the FIX reverted on every attempt the fill won. The
        // refused read is the only door that puts a local into
        // `Scene::physics_gate_uncertain`, and the `retain` in the pass takes a
        // vouched local back out, so the struck part standing in that set is what
        // separates the two doors and what an attempt has to show. An attempt that
        // left the record there through the whole refusal is counted and the rig runs
        // again, and the bound's message names which of the two it lost.
        if cs_gate(&scene, struck) && !cs_gate(&scene, unheld) {
            if scene.physics_gate_uncertain.contains(&struck) {
                break (
                    scene,
                    physics,
                    thread,
                    runtime,
                    struck,
                    dropper,
                    struck_item,
                );
            }
            whole_refused += 1;
        }
        assert!(
            attempt < CS_RIG_ATTEMPTS,
            "the rig ran {CS_RIG_ATTEMPTS} times and no attempt left the struck part in the \
             uncertain set, so no attempt refused a confirmation read: {whole_refused} of \
             them left the record at the two gates a batch refused whole also leaves it at, \
             and the rest answered the read, so the filler's post never landed between the \
             batch's answer and the read's post. The record reads the struck part at {} and \
             the part the worker does not hold at {}",
            cs_gate(&scene, struck),
            cs_gate(&scene, unheld),
        );
    };

    // ── The word comes back ──────────────────────────────────────────────────
    // The script's word moves back to the mask it stood at before the rig, which
    // is the review's own case: the record holds the gate the part was **placed**
    // with, the descriptor is built to the same gate, and the equality test at the
    // top of `sync_prim_bodies` compares the two and finds them the same. What
    // carries the part is then not the diff but the uncertainty the refused read
    // left, and the assertion after the turn below is the readout of whether it
    // did: the record has to come back to the gate the worker holds, which on the
    // fixed tree is the gate the script asks for and on the unfixed one is the
    // gate the worker was told to take and never confirmed.
    //
    // The stage below is the review's own continuation of this one, and the turn
    // is what stops the equality test from holding: the two descriptors differ in
    // rotation as well as in gate, the root takes the fall-through, and the retry
    // the uncertainty drives is a **body replacement** and not a gate flip.
    runtime.publish_subscription(
        SessionId::Item(struck_item),
        cs_bit(ObjectEvent::CollisionStart),
    );

    // ── The struck part is turned, and the worker refuses its replacement ────
    // Q932 review, the refused replacement, in the review's own account of how it
    // was measured: "After it observed the refused read, I restored the handler,
    // rotated the struck prim 180 degrees about its vertical axis, filled the live
    // worker queue, and ran one handoff. The cache reported subscribed and the
    // uncertainty mark was gone. I drained the queue and ran the regression's four
    // ordinary handoffs. The falling prim landed on the struck prim, but the
    // worker reported zero deliveries in 120 heartbeats."
    //
    // What the refusal leaves is the old body under the struck part at the gate the
    // refused read's setter wrote onto it — `false`, the gate the word had dropped
    // to — while the record above was already rewritten from the descriptor at the
    // gate the script wants. A worker whose request queue is at the bound answers
    // `Refusal::Full` to the replacement before its first setter, so the two stand
    // apart and the equality test finds them the same from the next frame on
    // however live the worker is.
    //
    // Both posts of the pass are refused here and not only the replacement's. The
    // unheld part's gate moved in the rig's middle stage and its chunk travels in
    // this pass with the replacement, so it is refused with it, nothing is vouched
    // and the `retain` clears nothing: the struck part stays in the set through the
    // refused replacement and not through the read that put it there, which is the
    // reading the assertion below takes and the one the review's "the uncertainty
    // mark was gone" contradicts.
    assert!(
        scene.objects.script_update_rotation(struck, CS_TURNED),
        "the struck part did not take the turn, so the root matches one of the four \
         in-place tests and the pass below is a gate flip and not a body replacement"
    );
    assert!(
        scene.objects.mark_changed(struck),
        "the turn raised no mark of its own — `script_update_rotation` writes the \
         runtime part and stops — so the root is not in the pass the refusal needs"
    );
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert!(
        cs_gate(&scene, struck),
        "the refused replacement did not leave the record claiming the gate the script \
         wants, so the root has nothing to lose when the equality test skips it"
    );
    assert!(
        scene.physics_gate_uncertain.contains(&struck),
        "the refused body replacement took the struck part out of the uncertain set: the \
         old body is where it was, at the gate the refused read's setter wrote, while the \
         record claims the descriptor's, and nothing looks at the root again from the \
         next frame on"
    );

    // Four ordinary frame handoffs, as the review's own count.
    for _ in 0..4 {
        hand_to_physics(&physics, &mut scene);
    }
    assert!(
        cs_gate(&scene, struck),
        "the restored word did not reach the record on an ordinary handoff, so the \
         attempt below measures a rig that reported nothing at all"
    );
    // And the retry ends, on both doors the rig carries: the struck part confirmed
    // by the setter answering `1` for it, and the unheld part by the read answering
    // nothing for it and the probe answering that the scene holds it neither as a
    // part nor as a welded child.
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the four handoffs left a local in the uncertain set, so its root is marked every \
         frame for as long as it stands and the retry never ends: the set still holds {}",
        scene
            .physics_gate_uncertain
            .iter()
            .map(|local| local.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    );

    // ── The dropper falls on the struck part, and the struck part is told ────
    assert!(
        scene
            .objects
            .set_text(dropper, Some("Dropper".to_owned()), None),
        "the edit that marks the dropper for the sync"
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        physics
            .scene_prim_state(dropper)
            .expect("the read")
            .is_some(),
        "the dropper is not in the worker's scene, so the contact below never happens \
         and the case would pass on a rig that reported nothing at all"
    );

    let struck_z = || {
        physics
            .scene_prim_state(struck)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let dropper_z = || {
        physics
            .scene_prim_state(dropper)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let mut deliveries = Vec::new();
    let mut seen = false;
    let mut reported = 0usize;
    let deadline = Instant::now() + CS_WAIT;
    let mut beats = 0u32;
    while !seen {
        assert!(
            Instant::now() < deadline && beats < CS_CHUNK_BEATS,
            "the struck part was told of nothing in {beats} heartbeats of \
             {CS_CHUNK_STEP:.3} s and the worker reported {reported} deliveries in all, \
             none of them against it, with the dropper at {} m and the struck part at {} \
             m: the refused confirmation read left the record at the gate the part was \
             placed with, the word came back to that same gate, and the diff skipped the \
             root against a record the worker had already moved past",
            dropper_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
            struck_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
        );
        physics
            .heartbeat(CS_CHUNK_STEP)
            .expect("the worker takes the heartbeat");
        beats += 1;
        deliveries.clear();
        physics.collision_deliveries(&mut deliveries);
        reported += deliveries.len();
        seen = deliveries.iter().any(|delivery| delivery.prim == struck);
    }
}

// ── The refused replacement, on its own ──────────────────────────────────────

/// A refused body replacement with no unconfirmed local before it: the local joins
/// the set on the refusal's own answer, its root is marked, and the falling prim is
/// still reported.
///
/// Q932 review, the refused replacement, over a rig of its own and beside the
/// refused-read rig above, which reaches the same desync through a door it has to
/// win a race to open. That rig refuses a **confirmation read** and turns the part
/// after; this one turns the part first and refuses the **replacement**, so the
/// refused replacement is the first thing that goes wrong and
/// `Scene::physics_gate_uncertain` is empty going in — which is the half of the
/// rule this case is the witness for: an error of a live worker makes every local
/// of the refused batch that may still have a body unconfirmed, *"also those that
/// were not in the set before"*.
///
/// **What the refusal leaves.** The turn matches none of the four in-place tests in
/// `sync_prim_bodies`, so the root takes the fall-through: the record is rewritten
/// from the turned descriptor at the gate the script wants, and the batch goes out
/// as a remove and a place. A worker whose request queue is at the bound answers
/// `Refusal::Full` before its first setter, so the old body stays where it was at
/// the gate the word had dropped it to — `false` — while the record claims `true`.
/// The equality test at the top of the loop then compares the two descriptors,
/// finds the same parts at the same gate, and skips the root from the next frame on
/// however live the worker is.
///
/// **Why the record is not the witness.** It reads `true` on both trees: it is
/// written from the descriptor before the batch is posted and the error arm keeps
/// it, which is the review's own "The cache reported subscribed and the uncertainty
/// mark was gone" — the review measuring the cache and finding it right. The desync
/// is the record's claim **and** the worker's body, so both are asserted, and the
/// delivery at the end is the only witness of the worker's half, no gate field being
/// readable from it ([`SceneCounts`]'s note in the rig above).
///
/// **And the retry.** `surviving` carries the part out of the fall-through and into
/// the match's error arm, which marks its root, and the root's next pass sends the
/// gate the script wants now whether or not it equals the record. The setter answers
/// `1` for a body the worker holds, so the part is vouched, confirmed and out of the
/// set on the first of the four handoffs — and it ends through the gate batch and
/// not through a replacement, which is why the turn is 180 degrees about the
/// vertical axis: the body the worker holds is the unturned one and the record
/// claims the turned descriptor, and a one-metre cube turned 180 degrees about its
/// vertical axis occupies the same space either way ([`CS_TURNED`]).
#[test]
fn a_refused_body_replacement_keeps_the_local_when_nothing_was_unconfirmed_before_it() {
    let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
    let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let turned_item = cs_item(CS_TURNED_UUID);
    let mut scene = object_scene(
        vec![
            cs_weld(&[CS_DROPPED_UUID], CS_FALL_AT, true, &[None]),
            cs_weld(&[CS_TURNED_UUID], CS_STUCK_AT, false, &[Some(turned_item)]),
        ],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let local = |uuid: u128| {
        scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(uuid))
            .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"))
    };
    let turned = local(CS_TURNED_UUID);
    let dropper = local(CS_DROPPED_UUID);

    // ── The turned part is placed, subscribed, and then unsubscribed ──────────
    assert!(
        scene.physics_placed.is_empty(),
        "a hand-built scene arrives with its roots already marked for the sync, so this \
         stage places the whole region and the case measures a body table it never meant \
         to fill"
    );
    assert!(
        scene
            .objects
            .set_text(turned, Some("Turned".to_owned()), None),
        "the edit that marks the turned part for the sync"
    );
    sync_prim_bodies(&physics, &mut scene, false);
    assert!(
        physics
            .scene_prim_state(turned)
            .expect("the read")
            .is_some(),
        "the turned part is not in the worker's scene, so the refused replacement below \
         has no old body to leave where it was and the case witnesses a claim on an empty \
         table rather than a body the worker kept"
    );
    assert!(
        !cs_gate(&scene, turned),
        "a soundless part is subscribed by the store's `hassound` alone, whose first \
         conjunct is `collision_sound_type >= 0`, so the stage below has no gate to take up"
    );

    // The word rises and the gate is answered whole: one entry, one chunk, the
    // record and the worker both at the gate the script asked for.
    runtime.mark(SessionId::Item(turned_item), 0);
    runtime.publish_subscription(
        SessionId::Item(turned_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        cs_gate(&scene, turned),
        "the turned part's word did not reach the record on an ordinary pass, so the \
         refusal below has nothing to leave the body standing at"
    );

    // The word comes back down and the gate is answered whole again, which is the
    // state the refusal leaves the body in: the worker holds the body at `false`
    // and the record stands with it. The route here is two ordinary passes and no
    // refusal, and the assertion before the refused handoff is what shows it left
    // the uncertain set empty.
    runtime.publish_subscription(SessionId::Item(turned_item), 0);
    hand_to_physics(&physics, &mut scene);
    assert!(
        !cs_gate(&scene, turned),
        "the word came back down and the record still claims the gate the script asked \
         for, so the refusal below leaves the two in agreement and the case witnesses no \
         desync at all"
    );

    // ── The word comes back, the part is turned, and the queue is full ────────
    // The review's own order: the handler restored, the prim rotated, the queue
    // filled, one handoff. The turn is what makes the root take the fall-through
    // instead of the gate-only branch, and the fill is what refuses the batch.
    runtime.publish_subscription(
        SessionId::Item(turned_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    assert!(
        scene.objects.script_update_rotation(turned, CS_TURNED),
        "the turned part did not take the turn, so the root matches one of the four \
         in-place tests, builds a gate group and travels in the gate batch instead of \
         the placement — a refusal the gate batch takes and the local leaving the set \
         where the fall-through used to"
    );
    assert!(
        scene.objects.mark_changed(turned),
        "the turn raised no mark of its own — `script_update_rotation` writes the part \
         and its stamp is the change window's, not the physics one — so the root is not \
         in the pass the refusal needs"
    );
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "a local was already in the uncertain set before the refusal, so the case cannot \
         tell the refused replacement's own answer from an earlier pass's: the set holds {}",
        scene
            .physics_gate_uncertain
            .iter()
            .map(|local| local.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    );
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert!(
        cs_gate(&scene, turned),
        "the refused replacement did not leave the record claiming the gate the script \
         wants, so the equality test below has nothing to skip the root against"
    );
    assert!(
        scene.physics_gate_uncertain.contains(&turned),
        "the refused body replacement ran nothing and left no local in the uncertain set, \
         so the old body is where it was at the gate the word had dropped it to while the \
         record claims the descriptor's, the equality test finds the two the same, and the \
         part is silent for the life of the region however live the worker is"
    );

    // Four ordinary frame handoffs, as the review's own count, and they **are** the
    // retry: the refusal wrote no root down, so each sync's head runs
    // `schedule_uncertain_roots`, which asks the store who owns `turned` now and
    // marks that root, and the mark is spent by the pass that raised it. Nothing
    // here reads the mark — the only call that reads it is the one that spends it —
    // and the witnesses are the set emptying over the four and the delivery at the
    // end. `a_scheduled_retry_marks_each_owning_root_once_and_nothing_else` below
    // is the case that counts what the schedule raises.
    for _ in 0..4 {
        hand_to_physics(&physics, &mut scene);
    }
    assert!(
        cs_gate(&scene, turned),
        "the retry did not reach the record on an ordinary handoff, so the attempt below \
         measures a rig that reported nothing at all"
    );
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the four handoffs left a local in the uncertain set, so its root is marked every \
         frame for as long as it stands and the retry never ends: the set still holds {}",
        scene
            .physics_gate_uncertain
            .iter()
            .map(|local| local.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    );

    // ── The dropper falls on the turned part, and the turned part is told ─────
    assert!(
        scene
            .objects
            .set_text(dropper, Some("Dropper".to_owned()), None),
        "the edit that marks the dropper for the sync"
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        physics
            .scene_prim_state(dropper)
            .expect("the read")
            .is_some(),
        "the dropper is not in the worker's scene, so the contact below never happens \
         and the case would pass on a rig that reported nothing at all"
    );

    let turned_z = || {
        physics
            .scene_prim_state(turned)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let dropper_z = || {
        physics
            .scene_prim_state(dropper)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    let mut deliveries = Vec::new();
    let mut seen = false;
    let mut reported = 0usize;
    let deadline = Instant::now() + CS_WAIT;
    let mut beats = 0u32;
    while !seen {
        assert!(
            Instant::now() < deadline && beats < CS_CHUNK_BEATS,
            "the turned part was told of nothing in {beats} heartbeats of \
             {CS_CHUNK_STEP:.3} s and the worker reported {reported} deliveries in all, \
             none of them against it, with the dropper at {} m and the turned part at {} \
             m: the refused body replacement left the record claiming the gate the script \
             wants and the worker's body at the gate the word had dropped it to, and the \
             diff's equality test skipped the root against a record it had written itself",
            dropper_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
            turned_z()
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
        );
        physics
            .heartbeat(CS_CHUNK_STEP)
            .expect("the worker takes the heartbeat");
        beats += 1;
        deliveries.clear();
        physics.collision_deliveries(&mut deliveries);
        reported += deliveries.len();
        seen = deliveries.iter().any(|delivery| delivery.prim == turned);
    }
}

/// A local the worker answers `Missing` for leaves the set on that answer, and its
/// root stops being scheduled: the retry ends on an answer of the worker's and not
/// on a confirmation, because a gate is a property of a body and there is no body
/// under the local to carry one.
///
/// The design's step 3, "It must end", and the reason it needs a case of its own
/// rather than an assertion inside the two above. FIX 5's probe arm already dropped
/// such a local from the set — "a phantom out of the set for good rather than
/// resending it for the life of the region" — and the mark used to be read off
/// `asked` and `vouched` alone, under which a local the worker answered `Missing`
/// for is asked about and never vouched, so its root was marked **every frame** for
/// the life of the claim: a frame, a chunk, a read and a probe per frame to resend a
/// post whose answer cannot change, the setter answering `Missing` to it every
/// time. The claim is corrected by the next sync that places the part, which takes
/// the descriptor's gate with it.
///
/// **The burn is the schedule's to avoid now, and not a filter's.**
/// `schedule_uncertain_roots` names a root while and only while one of its locals
/// stands in the set, so a local the probe answered `Missing` for leaves with it
/// and its root stops being named with no filter to tell three readings apart. What
/// this case can still read is the pass's own output and no more: the mark map is
/// empty after it, which says the pass spent what it raised and re-raised nothing,
/// and says nothing about whether the schedule named the root, because the schedule
/// runs inside the call that spends the mark it raises. It is empty on a tree that
/// never asked the question either, which is why the last stage moves a script's
/// word; `a_scheduled_retry_marks_each_owning_root_once_and_nothing_else` below is
/// the case that counts what the schedule raises directly.
///
/// **What the word does, and what puts the root in the pass.** Not the second of
/// those: the schedule at the head of the sync marks the root the set names, and
/// the uncertain set is what keeps the root out of the equality test's skip,
/// `old == prims && uncertain.is_empty()` (`run.rs:241`), the assertion at the top
/// of the stage having just proved the set holds this local. The word's work is
/// the gate the chunk carries — the store's `hassound` half alone, which stands at
/// `false` for a soundless part, against that half ORed with a script's
/// subscription — so the pass answers a gate a subscription asked for and not one
/// the descriptor was born with. And a word that stores nothing reads exactly as
/// no word at all: `publish_subscription` writes into a mark that stands and
/// publishes to an id with none nothing (`runtime.rs` 2230-2246), so the stage
/// registers the mark and asserts the mask landed rather than assuming the
/// publication took.
///
/// **Two refusals and no race.** The set is entered through the placement's live
/// error arm and not through a refused confirmation read, so the whole case is
/// [`cs_refused_handoff`] and one answered handoff: the first refusal claims a
/// part the worker never got — a root the record holds nothing for is in `place`
/// alone, so `surviving` is empty and the refusal takes nothing — and the second,
/// on the turned part, finds the local in both lists and the error arm takes it.
/// The third pass is answered, the queue being empty after each helper drains, and
/// its answer is the one the design names: the read answers nothing for the local
/// and the probe answers that the scene holds it neither as a part nor as a welded
/// child.
#[test]
fn a_local_the_worker_holds_no_body_for_leaves_the_set_and_its_root_stops_being_marked() {
    let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
    let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    // One part, and a script on it whose word stands at zero until the last stage.
    // The word is there for one reason and it is the case's own: it is what makes
    // the gate the chunk carries one a subscription asked for and not the store's
    // `hassound` half alone, which stands at `false` for a soundless part. It is
    // not what puts the root in the pass — the schedule marks it from the set one
    // stage above, and the set keeps the root out of the equality test's skip
    // however the two lists stand.
    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let phantom_item = cs_item(CS_TURNED_UUID);
    let mut scene = object_scene(
        vec![cs_weld(
            &[CS_TURNED_UUID],
            CS_STUCK_AT,
            false,
            &[Some(phantom_item)],
        )],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let phantom = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(CS_TURNED_UUID))
        .expect("the part admits");

    // ── The first refusal claims a body the worker never got ──────────────────
    assert!(
        scene.physics_placed.is_empty(),
        "a hand-built scene arrives with its roots already marked for the sync, so this \
         stage places the whole region and the case measures a body table it never meant \
         to fill"
    );
    assert!(
        scene
            .objects
            .set_text(phantom, Some("Phantom".to_owned()), None),
        "the edit that marks the part for the sync the full queue refuses"
    );
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert!(
        scene.physics_placed.contains_key(&phantom),
        "the refused placement took the claim back, so the record names no part the worker \
         holds none of and the turn below matches the record instead of taking the \
         fall-through"
    );
    assert!(
        physics
            .scene_prim_state(phantom)
            .expect("the read")
            .is_none(),
        "the worker holds a body for the part the refused placement claimed, so the probe \
         below answers `1` for it and the case witnesses a confirmation and not an absence"
    );
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the first refusal left a local in the uncertain set, which it cannot: a root the \
         record holds nothing for is in `place` alone, so `surviving` and `departed` are \
         both empty and the error arm has no local to take"
    );

    // ── The turn, and the refusal that takes the local ────────────────────────
    assert!(
        scene.objects.script_update_rotation(phantom, CS_TURNED),
        "the part did not take the turn, so the root matches the record and builds no \
         batch the refusal can take"
    );
    assert!(
        scene.objects.mark_changed(phantom),
        "the turn raised no mark of its own, so the root is not in the pass the refusal \
         needs"
    );
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert!(
        scene.physics_gate_uncertain.contains(&phantom),
        "the refused replacement left no local in the uncertain set, so the pass below \
         finds the record and the descriptor the same, skips the root and never asks the \
         worker the question this case is about"
    );

    // ── The word moves, and the pass that is answered ─────────────────────────
    // The gate the word moves to is the one the batch sends to a local the worker
    // holds nothing for. Two things put the root in the pass and both are read off
    // the store rather than written down by the refusal: the schedule at the head of
    // the sync marks the root the set names, and the refresh below marks every root
    // the record holds. The set is the record and the mark is derived from it, so
    // neither has to survive the refusal to be there.
    //
    // The refresh's mark has to stand before the publication, because
    // `publish_subscription` stores into a mark that stands and publishes to an id
    // with none nothing at all (`runtime.rs` 2230-2246). Without it the call is a
    // no-op, the flag never rises, the refresh marks no root and the gate never
    // moves — and this stage then reads as the pass it is on a tree that never took
    // the word, which is why the mask is asserted and not assumed.
    runtime.mark(SessionId::Item(phantom_item), 0);
    runtime.publish_subscription(
        SessionId::Item(phantom_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    assert_ne!(
        runtime.subscription_mask(&[phantom_item]),
        0,
        "the publication stored nothing, so no mark stood under the item and the word \
         moved no gate: the refresh marked no root, the gate below is the store's \
         `hassound` half alone, and the pass runs on the retry mark whatever the word \
         does"
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        physics
            .scene_prim_state(phantom)
            .expect("the read")
            .is_none(),
        "the pass placed a body for the local, so the chunk was answered whole and the \
         local was vouched rather than absent: the case witnesses a confirmation and not \
         an absence, and the mark below would be empty on a tree that never asked either"
    );
    assert!(
        !scene.physics_gate_uncertain.contains(&phantom),
        "the local the worker answered `Missing` for is still in the uncertain set, so \
         the probe arm's answer confirmed nothing and the root is marked every frame the \
         claim stands"
    );
    let marked = scene.objects.take_physics_dirty();
    assert!(
        marked.is_empty(),
        "the answered pass raised {} mark(s) after the local left the set: {:?}. The \
         schedule names a root while and only while one of its locals stands uncertain, so \
         a local the probe answered `Missing` for leaves with its root unmarked; a root \
         marked is a root the next frame re-derives and resends, and the case sends the \
         same post to the same local every frame for the life of the claim. The read is \
         the pass's own output and not the schedule's, the schedule having run inside the \
         call that spent the mark, so the count of what it raises is the case below's",
        marked.len(),
        marked
            .iter()
            .map(|(root, reason)| (*root, format!("{reason:?}")))
            .collect::<Vec<_>>(),
    );
}

// ── The part that travels in no chunk ────────────────────────────────────────

/// A linkset part whose gate did not move travels in no chunk, and the root it
/// belongs to is left unmarked by the pass whose chunk it was never in (Q932's
/// second self-review, on `asked.contains(&prim.local)` in the mark's filter, and
/// Q932's review on the list that filter read).
///
/// **The burn the conjunct existed for, and what replaced it.** `gate_deferred`
/// carries a root's **whole descriptor** (`run.rs` 368) while `gates` carries only
/// the parts whose gate moved and that root's uncertain ones (275-304), so a part
/// of the root in neither never leaves this thread: it is in no chunk, and `asked`
/// was the set of the locals the chunks **carried**. `vouched` was the subset the
/// worker answered and `absent` the subset the probe answered `Missing` for, so a
/// test over those two alone read that part as one the worker saw and did not
/// answer, and the root was marked for a resend every frame for the life of the
/// region -- which is the frame the mark exists to skip. `e09c293795` added the
/// conjunct for exactly that burn and the entry states it as the reason the set
/// exists, and no case reached it: every mark assertion in the file then sat on a
/// root whose every part was asked. Measured rather than reasoned, twice, and
/// `run.rs`'s hash verified restored after each: the conjunct lifted on the tree
/// with no case to reach it, the crate's whole library run **5651 passed, 0 failed,
/// 1 ignored**; and the conjunct lifted alone on this tree, **5652 passed, 1
/// failed, 1 ignored**, the one failure this case, reading `the short pass raised 1
/// mark(s) over a root whose one part the chunk carried … [(1, "Flags")]`.
///
/// The filter is gone with the list it filtered. `schedule_uncertain_roots` names a
/// root from `Scene::physics_gate_uncertain` and the store's ownership alone, so a
/// part in no chunk is in no set unless a refusal put it there, and the root of a
/// part that travels in no chunk is not named for it however the chunk was
/// answered. The burn is avoided structurally rather than filtered, and this case
/// is what is left of its witness: a refused **placement** claims a record and
/// places nothing, the word's pass answers the root's chunk short of a body the
/// worker holds, and the mark map is empty after it.
///
/// **How a part comes to travel in no chunk.** [`cs_weld`] gives every member the
/// invalid collision sound, so the root's gate stands at `false` and one word
/// published on it moves the root's own gate: 5425-5429's merge carries the root's
/// word to every member, and `apply_contact_subscription` ORs it into each
/// descriptor (`frame/scene_contact_subscription.rs` 193-203). The child here
/// keeps the **zero** sound instead, which is what a fresh part holds
/// (`stored_scene.rs` 24663) and what 5439's first disjunct subscribes on its
/// own, so its gate already stands at the value the merge writes to it. It is in
/// no `moved` list, the root holds no local of its in the uncertain set, and the
/// chunk carries the root alone. The child is the one part of the record no set
/// covers.
///
/// **Why the chunk has to be answered short.** Not for the filter's first conjunct
/// any more, `held.contains(root)`, which went out with the filter; for the
/// record's gate. A chunk answered **whole** vouches the root, and the blend below
/// writes a vouched part the descriptor's gate, so the record comes back claiming
/// the word's and the assertion below reads `true` for a gate the worker never
/// took. A chunk answered short reaches the read, the read answers nothing for the
/// part the worker holds no body for, the probe answers `Missing`, and the part
/// leaves the set as a local holding no body while the record keeps the gate it
/// was placed with. The first rig of this case did answer whole -- the linkset
/// placed, the word rising, the chunk vouched -- and lifting the conjunct left it
/// green: the module's run came back **16 passed, 1 failed**, and the failure was
/// the case beside this one. So the worker has to hold no body for the part the
/// record claims, which is what a refused placement leaves, and the chunk answers
/// `Missing` and the short arm runs.
///
/// **What puts the root in the pass, and what does not.** Not the refusal. A root
/// the record holds nothing for is in `place` alone, so it is in no `surviving` and
/// no `departed`, the refused placement takes nothing out of
/// `Scene::physics_gate_uncertain`, and `schedule_uncertain_roots` -- the whole of
/// the drive, running at the head of the next pass -- names no root for it. The
/// case measures that too, and it is the same contract the open point at the bottom
/// of `docs/found/Q932.md` is about one door later. The word raises the mark
/// instead, by the route production uses: `publish_subscription` lifts the flag and
/// `refresh_contact_subscriptions` marks every root the record holds
/// (`frame/scene_contact_subscription.rs` 233-245) before `sync_prim_bodies`
/// reads the dirty set.
///
/// **And the readings that make it a witness.** A root the pass never reached
/// leaves `take_physics_dirty()` empty exactly as one it reached and answered
/// does, so the case carries the fact that the word moved the descriptor instead
/// of assuming it, and does it twice. The word's own landing is asserted off
/// `subscription_mask`, because `publish_subscription` stores into a mark that
/// stands and publishes to an id with none nothing at all (`runtime.rs`
/// 2230-2246); and the control at the end turns the root, which takes the
/// fall-through and places the compound, so the record comes back written at 397
/// from the descriptor the word had already been ORed into and its gate for the
/// root reads `true`. That second reading is what licenses the claim that a chunk
/// was posted: `kept` holds whenever the record and the descriptor differ and only
/// the gate differs, and `kept` with a root that did not skip at 241 always
/// builds a non-empty `gates` -- the difference is a gate, so `moved` carries it,
/// or the two stand equal with `uncertain` non-empty, so the append carries it, and
/// the third case is the skip. The child's gate is read where it stands **before**
/// the word rises and again after, so the case carries the fact that it never
/// moved; and the root's is read after the short pass as well, because a chunk
/// answered whole vouches the root too and would leave the same mark for a reason
/// the conjunct has nothing to do with. Without any of the four, a tree that never
/// sent a chunk at all passes.
#[test]
fn a_part_of_the_root_the_chunks_never_carry_leaves_its_root_unmarked() {
    let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
    let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");

    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    let moved_item = cs_item(CS_MOVED_UUID);
    let mut group = cs_weld(
        &[CS_MOVED_UUID, CS_STOOD_UUID],
        CS_STUCK_AT,
        true,
        &[Some(moved_item), None],
    );
    // The child keeps a collision sound and the root keeps the helper's invalid
    // one. [`cs_weld`] writes the invalid sound to every member and its own doc
    // gives the reason -- a rig whose gates rise on its own would witness nothing
    // about the pass below -- and that is the root's reason here and not the
    // child's. The two have to differ for one published word to move one gate and
    // not two, and a soundless child would put both parts in the chunk and leave
    // the case with no part that travels in none.
    group.parts[1].collision_sound_type = 0;
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.script_runtime = Some(Arc::clone(&runtime));
    let local = |uuid: u128| {
        scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(uuid))
            .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"))
    };
    let moved = local(CS_MOVED_UUID);
    let stood = local(CS_STOOD_UUID);
    assert_ne!(
        moved, stood,
        "the two parts are one local, so the record holds one gate and the case has no \
         second part to leave untravelled"
    );

    // The gate of one part of the root's record, [`cs_gate`] widened to the whole
    // linkset: the record is keyed by root and both parts of this case live inside
    // one entry.
    let gate_of = |scene: &Scene, part: u32| -> bool {
        scene
            .physics_placed
            .get(&moved)
            .unwrap_or_else(|| panic!("the frame placed no bodies for the root {moved}"))
            .iter()
            .find(|prim| prim.local == part)
            .unwrap_or_else(|| panic!("the placed record holds no part for the local {part}"))
            .wants_contact_events
    };

    // ── A refused placement claims both parts and places neither ───────────────
    // The claim is what makes the chunk below answered short: the record names a
    // part the worker holds neither as a placed part nor as a welded child, so
    // `set_prim_contact_events` answers `Missing` for it, `found` comes back under
    // the count, and the short arm runs and puts the root in `held` (639).
    assert!(
        scene.physics_placed.is_empty(),
        "a hand-built scene arrives with its roots already marked for the sync, so this \
         stage places the whole region and the chunk below is answered whole, `held` stays \
         empty and the filter never runs"
    );
    assert!(
        scene
            .objects
            .set_text(moved, Some("Moved".to_owned()), None),
        "the edit that marks the root for the sync the full queue refuses"
    );
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert!(
        scene.physics_placed.contains_key(&moved),
        "the refused placement took the claim back, so the record names no part and the \
         pass below finds nothing to diff"
    );
    assert!(
        physics.scene_prim_state(moved).expect("the read").is_none(),
        "the worker holds a body for the part the record claims, so the chunk below is \
         answered whole, the root is vouched and the blend writes the descriptor's gate: \
         the record then claims a gate the worker never took and the reading below cannot \
         tell that from one it never was asked for"
    );
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the refused placement left a local in the uncertain set, which it cannot: a root \
         the record holds nothing for is in `place` alone, so `surviving` and `departed` \
         are both empty and the error arm has no local to take. An entry here would put \
         the child in the chunk through the append at 295-299, and the case would have no \
         part that travels in no chunk: {:?}",
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
    assert!(
        !gate_of(&scene, moved),
        "the root is subscribed by the store's `hassound` alone, whose first conjunct is \
         `collision_sound_type >= 0`, and [`cs_weld`] gives it the invalid sound, so the \
         word below has nothing to move"
    );
    assert!(
        gate_of(&scene, stood),
        "the child is subscribed by the store's `hassound` alone and holds the zero sound, \
         so its gate does not stand at `true` already, the word below moves two gates and \
         not one, and the child travels in a chunk like the root"
    );
    // The refusal owed no mark, and the case says so where it can be read. A root
    // the record held nothing for is in `place` alone, so it is in no `surviving`
    // and no `departed`, the set takes nothing from the refusal, and
    // `schedule_uncertain_roots` -- the whole of the drive, at the head of the next
    // pass -- names no root for it. The record's claim stands against an equality
    // test that skips it. The word below raises the mark by the route production
    // uses instead.
    assert!(
        scene.objects.take_physics_dirty().is_empty(),
        "the refused placement marked a root, so this assertion is the refusal's and not \
         the word's, and the case drives the retry off a mark the error arm owed on a \
         route it does not cover"
    );

    // ── The word rises, and the pass is answered short ─────────────────────────
    // `publish_subscription` lifts the flag and `refresh_contact_subscriptions`
    // marks every root the record holds before `sync_prim_bodies` reads the dirty
    // set, so the root is in the pass by the route production puts it there. The
    // mark registers the session first, and `publish_subscription` stores into a
    // mark that stands and publishes to an id with none nothing at all
    // (`runtime.rs` 2230-2246): every rig in this file that moves a gate calls the
    // two in this order, and the omission is silent -- the flag never rises, the
    // refresh marks no root, and the pass below never reaches this root at all.
    runtime.mark(SessionId::Item(moved_item), 0);
    runtime.publish_subscription(
        SessionId::Item(moved_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    assert_ne!(
        runtime.subscription_mask(&[moved_item]),
        0,
        "the publication stored nothing, so no mark stood under the item and the word \
         moved no gate: the record and the descriptor are the same, the equality test at \
         241 skips the root, and no chunk is built -- the mark below then reads empty on a \
         tree that never sent one, and the control at the end is what catches it"
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        !gate_of(&scene, moved),
        "the root's gate rose, so the chunk was answered whole and the root is vouched: \
         the blend below writes a vouched part the descriptor's gate, and the record then \
         claims the word's for a body the worker never got. A whole answer is what the \
         first rig of this case ran, and lifting the conjunct left that rig green"
    );
    assert!(
        gate_of(&scene, stood),
        "the child's gate is not the one the store gave it, so it moved and travelled in a \
         chunk after all"
    );
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the short pass left a local in the uncertain set, so the root joins the next diff \
         on its uncertainty and not on the mark, and the case witnesses a retry the rule \
         owes and not one the schedule raised: {:?}",
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
    let marked = scene.objects.take_physics_dirty();
    assert!(
        marked.is_empty(),
        "the short pass raised {} mark(s) over a root whose one part the chunk carried, \
         answered `Missing` for and left the set as a local the worker holds no body for, \
         and whose other part never left this thread: {:?}. The schedule names a root off \
         the set and the store's ownership alone, so neither of those two leaves anything \
         to name it for, and the read is the pass's own output rather than the schedule's \
         -- the schedule ran inside the call that spent the mark. A root marked is a root \
         the next frame re-derives and resends, so the frame spends a chunk, a read and a \
         post per frame for the life of the region",
        marked.len(),
        marked
            .iter()
            .map(|(root, reason)| (*root, format!("{reason:?}")))
            .collect::<Vec<_>>(),
    );

    // ── The control: the word did move the gate the record claims ──────────────
    // A root the pass never reached leaves `take_physics_dirty()` empty exactly as
    // one it reached and answered does, so the case carries the fact that the word
    // moved the descriptor instead of assuming it. The turn is not the gate's: it
    // takes the fall-through, the sync places the compound, and the record comes
    // back written at 397 from the descriptor the word had already been ORed into.
    assert!(
        scene.objects.script_update_rotation(moved, CS_TURNED),
        "the root did not take the turn, so the record and the descriptor still match and \
         the control below places nothing"
    );
    assert!(
        scene.objects.mark_changed(moved),
        "the turn raised no mark of its own, so the root is not in the pass the control \
         needs"
    );
    hand_to_physics(&physics, &mut scene);
    assert!(
        physics.scene_prim_state(moved).expect("the read").is_some(),
        "the control placed nothing, so the gate below is the one the refused placement \
         wrote and not the one the worker was given"
    );
    assert!(
        gate_of(&scene, moved),
        "the record's gate for the root is the store's `hassound` half alone and not the \
         descriptor the word was ORed into, so the word never moved it: the pass above \
         skipped the root at 241, sent no chunk, and the mark it read empty was empty \
         because no chunk ran and not because the filter told the child apart from a part \
         the worker never saw"
    );
}

// ── The short answer whose confirmation read is refused ───────────────────────

/// A placement the worker answers one-short and the read that would correct it is
/// refused: the batch's locals stay unconfirmed and their roots are marked
/// (Q932's second self-review, on `reconcile_placed`'s `false` arm at `run.rs`
/// 917-920).
///
/// **The door no case reached.** `reconcile_placed` returns `bool` for one reason
/// -- so the caller can tell a settled batch from a refused confirmation read --
/// and its `false` arm is the only new door into `Scene::physics_gate_uncertain`
/// from the placement side. The refused-read rig beside it refuses the **gate
/// batch's** read (700); the two refused-replacement cases reach the set through
/// the live `Err` arm's `surviving` (967) or the probe's `Missing` arm (675);
/// `a_reconcile_the_stopped_worker_cannot_answer_drops_the_claims` calls
/// `reconcile_placed` **directly** with a stopped worker and never runs the
/// caller's pair; and `a_mixed_batch_keeps_the_held_part_and_drops_only_the_refused_claim`
/// drives this same short `Ok` with a **live** worker, so its read answers and the
/// `true` arm runs. Lifting either call at 918 or 919 left the suite green.
///
/// **Both doors are witnessed now, each by its own mutation and at its own
/// line.** The pair ran one door at a time on the crate's whole library run,
/// `run.rs`'s hash verified restored after each, and both legs read the same
/// figure: `5652 passed, 1 failed, 1 ignored`. Lifting 919 alone leaves the set
/// filled and the root unmarked, and the case reddens at the mark assertion
/// inside the drain — `the refused read raised no mark for the root … : []` in
/// 183.74 s — with the 96-attempt cap **not** firing, so the refusal is still
/// the refusal and not a rig that never produced one. Lifting 918 alone leaves
/// the mark rising and the set empty, and the case reddens at the cap instead —
/// `the rig ran 96 times and no attempt left the batch in the uncertain set` in
/// 185.55 s — and the mark assertion is never reached. An earlier round lifted
/// both together, with the filter's `asked` conjunct as well, and reddened at
/// the cap alone; the pair apart is what tells the two doors.
///
/// **Why the fill stops one short, which is the review's prescription corrected.**
/// The review asked for "a full queue parked through `Physics::hold_worker`, as
/// `cs_refused_handoff` already does", and a queue **at** the bound refuses
/// `sync_scene_prims` itself: the match takes the `Err` arm at 859, `surviving` is
/// empty on a first placement, and the door walked is 900 and not 848 -- the one
/// the two refused-replacement cases already hold. The sync has to be **posted and
/// answered short** for the read to be reached at all, so the fill stops at
/// `REQUEST_QUEUE - 1` and the hold opens after it, which is the same fill the
/// refused-read rig uses for the same reason and the same deadlock it documents at
/// 2764-2773: the sync's post takes the slot the hold was left for.
///
/// **And the race is the rig's own, not this case's.** The sync's post and the
/// read's are twenty lines apart inside one call with `Physics::with_scene`
/// blocking between them, so the queue has to be brought back to the bound by a
/// thread while the call waits. The loop runs to `CS_RIG_ATTEMPTS` for the reason
/// the rig above gives, and a lost attempt is one of two the entry tells apart: a
/// read that answered settles the batch and leaves the entry with the one claim
/// the worker holds, and a sync the bound refused whole leaves it with both. Only
/// the refused read leaves the set filled.
///
/// **The three readings of the entry, and this is the middle one.** An answered
/// read keeps one of the batch's two claims (`a_mixed_batch_...`); a read a **live**
/// worker refused keeps them both, on `worker_is_gone`'s reason -- the worker may
/// still hold the bodies the sync placed (`reconcile_placed`'s own doc, 1201-1203);
/// and a read of a worker that is **gone** keeps neither and takes the claims back
/// (`physics_sit_replay.rs` 582). The entry's length is what tells the three apart,
/// and it is the reason the assertion below reads it and not only the set.
///
/// **The short answer's source is the NaN child**, the same refusal
/// `a_mixed_batch_...` drives: admission's clamp lets a NaN scale through because
/// both of its comparisons are false for NaN, and the finite guard refuses it in
/// `place_prim`. So the batch is two locals and the answer is one.
#[test]
fn a_short_answer_whose_read_is_refused_leaves_the_batch_unconfirmed() {
    let mut attempt = 0usize;
    let (mut scene, physics, root, child) = loop {
        attempt += 1;
        let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
        let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
        let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
        physics
            .set_scene_terrain(&cells)
            .expect("the terrain is laid");

        let mut group = cs_weld(
            &[CS_SHORT_ROOT_UUID, CS_SHORT_CHILD_UUID],
            CS_STUCK_AT,
            true,
            &[None, None],
        );
        group.parts[1].shape.scale = [f32::NAN; 3];
        let mut scene = object_scene(
            vec![group],
            crate::culling::settings(false, false, 5000.0, 32.0),
        );
        let root = scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(CS_SHORT_ROOT_UUID))
            .expect("the root admits");
        let child = scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(CS_SHORT_CHILD_UUID))
            .expect("the child admits");
        assert_ne!(child, root, "the refused part is the child, not the root");

        // The arrival marks are spent before the rig and the root is marked after
        // them, so the only mark the rig can raise is the retry it owes. `all`
        // would carry every live root without spending them, and a mark the scene
        // arrived with is indistinguishable from one a refusal raised.
        scene.objects.take_physics_dirty();
        assert!(
            scene.objects.mark_changed(root),
            "the root is not in the pass the rig drives"
        );

        // ── The worker parked, and the queue filled to one slot short ──────────
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        physics
            .hold_worker(entered_tx, release_rx)
            .expect("the parked heartbeat reaches the worker");
        entered_rx
            .recv_timeout(CS_WAIT)
            .expect("the worker is inside the held heartbeat");

        // The shareable handle and not a `&Physics`, because the fill is a thread
        // of its own and the pass below runs on this one: `Physics` is `Send` and
        // not `Sync`, so two `&Physics` on two threads would want `Physics: Sync`.
        // The rays are [`CS_SIT_LOCAL`]'s, for the reason the rig above gives.
        let handle = physics.handle();
        let stop = AtomicBool::new(false);
        let stop_flag = &stop;
        let mut waiting = std::thread::scope(|scope| {
            // The guard puts the store **before** the join: the filler's only exit
            // is the flag and the scope joins it, so a panic inside
            // `sync_prim_bodies` below -- a dead worker makes `with_scene`'s answer
            // recv fail, and the call carries `.expect`s of its own -- unwinds past
            // any store and leaves the filler spinning on refusals for the life of
            // the process, with the join then blocking on it.
            struct FillStop<'a>(&'a AtomicBool);
            impl Drop for FillStop<'_> {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::Release);
                }
            }
            let filler = scope.spawn(move || {
                let mut waiting = Vec::new();
                let mut opened = false;
                while !stop_flag.load(Ordering::Acquire) {
                    let receiver = handle.sit_ray_post(
                        CS_SIT_LOCAL,
                        CS_FALL_AT,
                        [0.0, 0.0, 1.0],
                        [0.0, 0.0, 0.0],
                    );
                    // Four outcomes and not two, because `try_recv` takes the answer
                    // with it: a post the worker has already served answers
                    // `Ok(Ok(_))` **at the check**, and pushing that receiver hands
                    // the drain below one with nothing in it. The rig above carries
                    // the measurement that makes the arm load bearing.
                    match receiver.try_recv() {
                        Err(mpsc::TryRecvError::Empty) => waiting.push(receiver),
                        Ok(Err(_)) | Ok(Ok(_)) | Err(mpsc::TryRecvError::Disconnected) => {}
                    }
                    if !opened && waiting.len() >= REQUEST_QUEUE - 1 {
                        opened = true;
                        let _ = release_tx.send(());
                    }
                }
                waiting
            });
            // The pass, on this thread: it posts the sync, blocks inside
            // `Physics::with_scene` on the answer, and posts the read.
            {
                let _stop = FillStop(stop_flag);
                sync_prim_bodies(&physics, &mut scene, false);
            }
            filler.join().expect("the filler thread")
        });
        let total = waiting.len();
        assert!(
            total >= REQUEST_QUEUE - 1,
            "the filler took only {total} posts, so the queue was never at the bound when \
             the pass below ran and the read was not refused for the reason this case names"
        );
        // The queue has to be empty again before the answered pass below, or its
        // batch and its read are refused for a reason this case does not name. The
        // answers come in the order the posts went in, so the scan runs forward
        // from a cursor and not from the front every time.
        let mut pending = total;
        let mut cursor = 0usize;
        let drained = Instant::now() + Duration::from_secs(30);
        while pending > 0 {
            for receiver in &mut waiting[cursor..] {
                if receiver.try_recv().is_ok() {
                    cursor += 1;
                    pending -= 1;
                } else {
                    break;
                }
            }
            assert!(
                Instant::now() < drained,
                "{pending} of the {total} sit rays the filler queued were never answered once \
                 the pass finished, so the worker is not serving the request queue again and \
                 the answered pass below would be refused for a reason this case does not name"
            );
            if pending > 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        // ── The attempt's verdict ──────────────────────────────────────────────
        if scene.physics_gate_uncertain.contains(&root)
            && scene.physics_gate_uncertain.contains(&child)
        {
            break (scene, physics, root, child);
        }
        assert!(
            attempt < CS_RIG_ATTEMPTS,
            "the rig ran {CS_RIG_ATTEMPTS} times and no attempt left the batch in the \
             uncertain set, so no attempt refused a confirmation read: the sync's post and \
             the read's are twenty lines apart inside one call and the filler's post never \
             landed between them. The entry holds {} of the batch's two claims, which is a \
             read that answered and not a sync the bound refused whole -- a whole refusal \
             leaves both and a settled one leaves the single claim the worker holds",
            scene
                .physics_placed
                .get(&root)
                .map_or(0, |entry| entry.len()),
        );
    };

    // ── The entry a live worker's refusal leaves ───────────────────────────────
    let entry = scene.physics_placed.get(&root).expect(
        "a live worker's refusal keeps the batch's claims, so the entry goes only on \
                 a read of a worker that is gone",
    );
    assert_eq!(
        entry.len(),
        2,
        "the entry keeps {} of the batch's two claims and an answered read would have kept \
         one: the refused child's claim goes only on a read that names it, and this one was \
         refused",
        entry.len()
    );
    assert_eq!(
        entry[0].local, root,
        "the held root keeps its claim, and the record is the descriptor's order"
    );
    assert_eq!(
        entry[1].local, child,
        "the refused child keeps its claim beside the root's, which is the live worker's \
         refusal and not the gone worker's retraction"
    );

    // ── The retry the refusal owes, and the pass that pays it ──────────────────
    // The refusal wrote no root down and the set is the whole of the drive, so the
    // pass below raises the mark itself at its head: `schedule_uncertain_roots`
    // asks the store who owns each of the batch's two locals **now**, gets the one
    // root that owns both, marks it, and the pass spends the mark it raised. The
    // root joins the diff on its uncertainty and not on a descriptor that differs --
    // the record and the store agree on both parts -- and the chunk it sends carries
    // both at the gate they stand at. The child's entry answers `Missing` from the
    // setter and `None` from the read, so the probe arm takes it out as a local
    // holding no body, and the pass's intersection of the set with the vouched
    // locals takes the root out. A rig that stopped at the refusal would witness a
    // set nothing ever empties.
    sync_prim_bodies(&physics, &mut scene, false);
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the answered pass left {} of the batch uncertain: {:?}, so the retry the refusal \
         owed is a retry the frame pays every frame for as long as the desync stands",
        scene.physics_gate_uncertain.len(),
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
    let left = scene.objects.take_physics_dirty();
    assert!(
        left.is_empty(),
        "the answered pass raised {} mark(s) over a root it had just settled: {:?}, so the \
         mark the schedule owed is raised behind the take that spends it rather than ahead \
         of it, and the root is visited again on the pass after this one for a local that \
         has left the set",
        left.len(),
        left.iter()
            .map(|(marked_root, reason)| (*marked_root, format!("{reason:?}")))
            .collect::<Vec<_>>(),
    );
}

// ── The schedule: the review's child, and the three cases around it ──────────

/// The gate the record claims for one part, in the entry the root that owns it
/// names.
///
/// [`cs_gate`] reads a root's own part out of the root's entry, and a part is not
/// always in an entry of its own: a member of a linkset stands in its root's, and
/// a part that became a root stands in one the same handoff wrote for it. The
/// review's child is the second kind, and the question the case asks of it — does
/// the record claim the gate the script wants — is the same question either way.
///
/// **The entry is the one the part's own root names, and not whichever entry
/// happens to hold it.** `Scene::physics_placed` is keyed by root and the sit
/// route reads it that way (`physics_sit.rs` 300-303 asks for the root part's
/// local), so the root is the key the record answers to. A search over every
/// entry is a coin flip once a link has left one behind: the record then holds an
/// entry under the root the part stopped belonging to **as well as** under the
/// root it answers to now, the two claim different gates for the same local, and
/// `HashMap`'s iteration order varies per process. Measured, not reasoned — the
/// linked-child case below reddened at its record assertion on one run of the
/// whole module and passed on a run of it alone, the two runs differing in
/// nothing the case does. `docs/found/Q932.md` carries the residue under "Open: a
/// link leaves the old root's entry in the record".
fn cs_recorded_gate(scene: &Scene, part: u32) -> bool {
    let root = scene
        .objects
        .describe(part)
        .unwrap_or_else(|| panic!("the store holds no part for {part}"))
        .root_local_id;
    let entry = scene.physics_placed.get(&root).unwrap_or_else(|| {
        panic!(
            "the record holds no entry for the root {root} that owns the part {part}, so the \
         handoff that placed the part wrote its bodies under a root the store no longer \
         answers as its own"
        )
    });
    entry
        .iter()
        .find(|prim| prim.local == part)
        .unwrap_or_else(|| {
            panic!("the entry the root {root} holds names no body for the part {part} it owns")
        })
        .wants_contact_events
}

/// The local one uuid of a rig names, the panic carrying the figure and not a
/// bare `None`. The four cases below take their locals through it rather than
/// through a closure over `scene`, so the borrow ends where the local is read and
/// the case is free to take `scene` mutably afterwards.
fn cs_local(scene: &Scene, uuid: u128) -> u32 {
    scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(uuid))
        .unwrap_or_else(|| panic!("the store holds no part for {uuid:#x}"))
}

/// The review's rig, staged: the worker over one backend step, the terrain, the
/// script thread, and a hand-built scene of `groups` with **every** root marked
/// and placed in one pass.
///
/// The four cases at the foot of this file differ in what they do to one part
/// **after** this stage and in what they then ask of the retry, and all four
/// start here, so the stage is one helper and not four copies of it. Two things
/// it does that a case could not leave to itself:
///
/// - **Every root is marked.** `StoredScene::admit` writes no physics mark, so a
///   hand-built scene arrives unmarked and a root is placed by an edit of its own
///   — which is what the chunking rig above does one stage at a time, and why
///   its first stage places the faller's pair alone, the four body slots
///   [`CS_WELD_INI`] gives not fitting a whole region at once. Marking every group
///   here does fit: the reviewed linkset's two static parts and the faller are
///   three bodies over the terrain's, the deleted-root case carries two by dropping
///   the faller, and the linked-child case carries the same three by swapping it
///   for the root it links into. No heartbeat runs inside the stage, so the faller
///   has not moved by the time it answers.
/// - **The script thread comes back with the rig.** `ScriptThread`'s `Drop` stops
///   the thread (`thread.rs` 12955-12959), so a helper that returned the runtime
///   alone would retire the thread the cases publish their words to.
///
/// What the stage has to prove is not the same in all four — one needs the child
/// in the worker's scene and the faller over it, one needs nothing placed but the
/// pair — so the asserts on its result stay in the case and not here.
fn cs_detached_rig(
    groups: Vec<crate::ObjectGroup>,
) -> (Physics, Scene, ScriptThread, Arc<SharedRuntime>) {
    let config = Config::parse(CS_WELD_INI).expect("the region ini parses");
    let physics = Physics::start(&config, CS_CHUNK_STEP as f32).expect("the worker starts");
    let cells = vec![CS_PHYS_GROUND; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics
        .set_scene_terrain(&cells)
        .expect("the terrain is laid");
    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    // The roots are read off the uuids before the groups move into the scene: the
    // local ids are handed out in part order by the allocator above, and a root is
    // found by the uuid its own group carries rather than by an index into a
    // record the helper has no other handle on.
    let seeds: Vec<Uuid> = groups.iter().map(|group| group.parts[0].uuid).collect();
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.script_runtime = Some(Arc::clone(&runtime));
    for seed in &seeds {
        let root = scene
            .objects
            .local_id_of_uuid(*seed)
            .unwrap_or_else(|| panic!("the store holds no part for a group's root {seed:?}"));
        assert!(
            scene.objects.set_text(root, Some("Rig".to_owned()), None),
            "the edit that marks the root {root} for the sync"
        );
    }
    hand_to_physics(&physics, &mut scene);
    (physics, scene, thread, runtime)
}

/// The roots one schedule marks, and nothing else.
///
/// A pass raises its marks and spends them in the same call: the schedule runs at
/// the head of [`sync_prim_bodies`] and the `take` is the next thing the function
/// does, so a case that read the map out of a handoff would read one the sync had
/// already emptied. The three cases above read the set and not the map for that
/// reason. This runs the schedule on its own and spends what it raises, and the
/// marks already in the map go **first**, so what comes back is the schedule's
/// and not a mark some route the case ran earlier left behind — which is the
/// whole of the linked-child case's witness, that link committing its own root.
fn cs_scheduled(scene: &mut Scene) -> Vec<u32> {
    scene.objects.take_physics_dirty();
    schedule_uncertain_roots(scene);
    scene
        .objects
        .take_physics_dirty()
        .into_iter()
        .map(|(root, _)| root)
        .collect()
}

/// A child detached during a refused replacement is found by the root that owns it
/// **now**, and told of the contact the falling prim makes on it (Q932, the
/// independent review's one FIX, over the review's own reproduction).
///
/// **The two facts that drifted apart.** The frame keeps the set of uncertain
/// locals and, beside it, a list of roots to visit again; the list is written on
/// the way out of a refusal and read on the next handoff, and a part that moves
/// between the two makes it stale. The review measured the stale one, and its three
/// figures are the reviewed commit `55099029ec`'s and not this tip's: at `run.rs` 967
/// every surviving local of the refused batch goes into the set, and at 968 only the
/// roots that had a **previous placement entry** (394 extends that on the
/// fall-through alone) are scheduled. A detached child owns its own
/// placement entry from the handoff that refuses, its body survives under the same
/// local id, and the retry visits only its former root — so the gate the script
/// asked for never reaches the body and the part is silent for the life of the
/// region. Pin10 applies the subscription to every part of the root when its
/// masked events change (`SceneObjectGroup.cs` 3118-3125) and enables the part's
/// collision reports at `SceneObjectPart.cs` 5439-5449, which is why the child's
/// own handler is the thing owed and not the root's.
///
/// **The rig, and the order the review's measurement needs.** A two-part **static**
/// linkset at [`CS_STUCK_AT`] — the child carrying the word and the root carrying
/// the grant the delink reads — and the review's falling prim at
/// [`CS_DETACHED_FALL_AT`]. Stage one marks both roots and places the whole region,
/// so the faller hangs at its 3.0 m and neither body has moved when the word rises.
/// Then the word rises, the child is detached through the script delink path, and
/// the queue is filled for **that** handoff — and no handoff runs between the word
/// and the delink, which is the whole of why the case is not vacuous: the batch that
/// carries the delink is a *placement* batch and not a gate batch, so it is refused
/// before its first setter and the child's body stands at the gate it was placed
/// with while the record claims the word's. A rig that answered a handoff between
/// the two would leave the worker holding the right gate and the case would measure
/// nothing.
///
/// **Why both locals enter the set.** `commit_solo` ends on
/// `mark_physics_dirty(&mut runtime.physics_dirty, id, PhysicsDirty::Flags)`
/// (`stored_scene.rs` 7531) for each part it commits, so the root and the child are
/// both in the pass. The root falls through — its record holds the pair and its
/// descriptor holds the one — so its two locals go into `remove` and the root into
/// `place`; the child has no entry of its own to fall through and lands in `place`
/// alone. `surviving` is what both lists name, and that is both of them, so the
/// live worker's `Refusal::Full` puts both in the set.
///
/// **What the retry owes, and what only the old code got wrong.** Under the list,
/// `replaced_roots` holds the root alone: the child had no previous placement
/// entry, so 968 never named it and nothing visits it again — the child stands in
/// the set "still uncertain" after the queue drains and four ordinary handoffs run,
/// which is the review's own reading of the frame's state at that point. Under the
/// set, `schedule_uncertain_roots` asks the store who owns each local **now** and
/// gets the child's own id back, because `delink_part` (`link.rs` 892-897) wrote
/// the world position into the child's `group_position`, zeroed its offset and
/// cleared its parent, and `commit_solo` dissolved its `link_of` entry.
///
/// **The witness is the delivery and not the record.** Both readings of the record
/// are `true` — the review measured the cache and found it right — and no gate
/// field is readable off the worker from here, so the falling prim at
/// [`CS_DETACHED_FALL_AT`] is the witness of the worker's half exactly as it is in
/// the two rigs above: 1.5 m of fall over the child's own one-metre box, and the
/// child told of it. The set's own emptiness is asserted after the deliveries, as
/// the review's second reading, and the failure message carries both.
#[test]
fn a_child_detached_during_a_refused_replacement_is_found_by_its_own_root() {
    let root_item = cs_item(CS_DETACHED_ROOT_UUID);
    let child_item = cs_item(CS_DETACHED_CHILD_UUID);
    let (physics, mut scene, _thread, runtime) = cs_detached_rig(vec![
        cs_weld(
            &[CS_DETACHED_ROOT_UUID, CS_DETACHED_CHILD_UUID],
            CS_STUCK_AT,
            false,
            &[Some(root_item), Some(child_item)],
        ),
        cs_weld(
            &[CS_DETACHED_FALLER_UUID],
            CS_DETACHED_FALL_AT,
            true,
            &[None],
        ),
    ]);
    let struck = cs_local(&scene, CS_DETACHED_ROOT_UUID);
    let child = cs_local(&scene, CS_DETACHED_CHILD_UUID);
    let faller = cs_local(&scene, CS_DETACHED_FALLER_UUID);
    assert_ne!(
        child, struck,
        "the two parts are one local, so the delink names the root and the rig has no child \
         to detach"
    );

    // ── The linkset and the faller are placed, and both stand at their own gates ─
    // The stage placed both, and no heartbeat ran inside it, so the faller hangs
    // at its 3.0 m through the word, the delink and the refusal and falls once,
    // as the two rigs above leave their dropper to do.
    assert!(
        physics.scene_prim_state(child).expect("the read").is_some(),
        "the child is not in the worker's scene, so the refusal below has no body to leave \
         standing at the gate the word was to move it to"
    );
    assert!(
        physics
            .scene_prim_state(faller)
            .expect("the read")
            .is_some(),
        "the faller is not in the worker's scene, so the contact below never happens and \
         the case would pass on a rig that reported nothing at all"
    );
    assert!(
        !cs_recorded_gate(&scene, child),
        "the child's gate is not the store's `hassound` half alone, which [`cs_weld`] gives \
         every member, so the word below moves no gate and the delivery at the end is the \
         one the part was born subscribed for"
    );

    // ── The word, the delink, and no handoff between them ──────────────────────
    // The mark registers the session first, for `publish_subscription` stores into
    // a mark that stands and publishes to an id with none nothing at all
    // (`runtime.rs` 2230-2246), and the mask is asserted because a publication
    // that stored nothing reads exactly as one that landed.
    runtime.mark(SessionId::Item(child_item), 0);
    runtime.publish_subscription(
        SessionId::Item(child_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    assert_ne!(
        runtime.subscription_mask(&[child_item]),
        0,
        "the publication stored nothing, so no mark stood under the item and the word moved \
         no gate: the child's body is at the gate it was placed with for the reason the \
         record is rather than the rig is, and the case witnesses a script that never ran"
    );
    assert_eq!(
        scene.scene_call(
            &cs_break_link_call(struck, root_item, 2),
            None,
            Some(&physics)
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the delink did not answer the core's void, so it refused at one of the gates \
         `scene_break_link` reads before the plan (frame.rs 32420-32447) and the child is \
         still a member of its root's linkset"
    );
    // The child is its own root now, and the root is its own: the two answers
    // `describe` gives, which is the question `schedule_uncertain_roots` asks the
    // store at the head of the next pass.
    assert_eq!(
        scene
            .objects
            .describe(child)
            .map(|facts| facts.root_local_id),
        Some(child),
        "the detached child still answers a root that is not itself, so the store has not \
         dissolved its linkset entry and the schedule would name the former root exactly as \
         the list of roots did"
    );
    assert_eq!(
        scene
            .objects
            .describe(struck)
            .map(|facts| facts.root_local_id),
        Some(struck),
        "the broken linkset's root does not answer itself, so the plan left it a member of \
         a group and the delink ran nothing"
    );
    // The record is the linkset's still: the delink writes no record, and the pair
    // under the old root is what the refused batch removes and places again.
    let entry = scene
        .physics_placed
        .get(&struck)
        .expect("the record holds the linkset the delink left");
    assert_eq!(
        entry.len(),
        2,
        "the record holds {} part(s) for the root the delink broke, so a pass ran between \
         the delink and the refusal and rewrote it: the child would own an entry of its own \
         already and the refusal would take nothing from it",
        entry.len()
    );
    assert!(
        entry.iter().any(|prim| prim.local == child),
        "the record does not name the child under its former root, so the batch below has \
         no local of the child to leave in `surviving` and the set is the root's alone: {:?}",
        entry.iter().map(|prim| prim.local).collect::<Vec<_>>(),
    );

    // ── The queue is filled for that handoff ───────────────────────────────────
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert!(
        physics.scene_prim_state(child).expect("the read").is_some(),
        "the child's body did not survive the refusal under its own local id, so the retry \
         has a body to place rather than a gate to resend and the case measures a placement"
    );
    assert!(
        cs_recorded_gate(&scene, child),
        "the record does not claim the gate the script wants for the child, so the worker \
         and the record agree and nothing is owed: the case measures a gate that never moved"
    );
    let uncertain = scene
        .physics_gate_uncertain
        .iter()
        .copied()
        .collect::<Vec<_>>();
    assert!(
        uncertain.contains(&child),
        "the detached child is not in the uncertain set, so the refusal took nothing from \
         it and the retry owes it no gate: the set holds {}",
        uncertain
            .iter()
            .map(|local| local.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    );
    assert!(
        uncertain.contains(&struck),
        "the root is not in the uncertain set either, so the refusal ran nothing at all and \
         the queue was not at the bound: the set holds {}",
        uncertain
            .iter()
            .map(|local| local.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    );

    // ── The queue drains and four ordinary handoffs run, as the review's count ──
    for _ in 0..4 {
        hand_to_physics(&physics, &mut scene);
    }
    assert!(
        cs_recorded_gate(&scene, child),
        "the retry did not reach the record's gate for the child on an ordinary handoff, so \
         the attempt below measures a rig that reported nothing at all"
    );

    // ── The falling prim lands on the child, and the child is told ─────────────
    // No pass here, and no edit: the faller was placed in the first stage and has
    // hung at its 3.0 m through the word, the delink, the refusal and the four
    // handoffs, so the heartbeats below are the only thing that moves it. The
    // partial-application rig leaves its dropper to the last stage for that
    // reason; this one reaches it by marking both roots in the one stage.
    let mut deliveries = Vec::new();
    let mut seen = false;
    let mut reported = 0usize;
    let deadline = Instant::now() + CS_WAIT;
    let mut beats = 0u32;
    let height = |local: u32| {
        physics
            .scene_prim_state(local)
            .expect("the prim readout")
            .map(|state| state.position[2])
    };
    while !seen {
        assert!(
            Instant::now() < deadline && beats < CS_CHUNK_BEATS,
            "the detached child was told of nothing in {beats} heartbeats of \
             {CS_CHUNK_STEP:.3} s and the worker reported {reported} deliveries in all, \
             none of them against it, with the faller at {} m and the child at {} m: the \
             refusal left both locals uncertain and the retry visited the root that had a \
             previous placement entry and not the child that now owns one of its own, so \
             the gate the word asked for never reached the body the refusal left standing. \
             The uncertain set held {:?} after the four handoffs",
            height(faller)
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
            height(child)
                .map(|z| format!("{z:.4}"))
                .unwrap_or_else(|| "gone".to_owned()),
            scene
                .physics_gate_uncertain
                .iter()
                .copied()
                .collect::<Vec<_>>(),
        );
        physics
            .heartbeat(CS_CHUNK_STEP)
            .expect("the worker takes the heartbeat");
        beats += 1;
        deliveries.clear();
        physics.collision_deliveries(&mut deliveries);
        reported += deliveries.len();
        seen = deliveries.iter().any(|delivery| delivery.prim == child);
    }

    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the deliveries came and {} of the batch's locals still stand uncertain: {:?}, so \
         the retry ended on the falling prim's contact and not on an answer of the worker, \
         and the root the schedule names is a root the frame visits again for as long as \
         the claim stands",
        scene.physics_gate_uncertain.len(),
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
}

/// A child linked into another root before the retry is found by **that** root
/// (Q932, the manager's second case for the schedule).
///
/// **What changes and what does not.** The reviewed pair stands where the case
/// above left it and the word is the child's, so the refused batch is a *gate*
/// batch and not a placement: nothing moved a descriptor, `remove` stays empty and
/// `surviving` is never computed, and the child alone enters the set. Then the
/// viewer links. `object_link` is `HandleObjectLink` → `Scene.Inventory.LinkObjects`
/// (`frame.rs` 42468) and `link_objects` resolves the listed part to **its** root
/// and collects that root's whole group (42506-42513), so the pair crosses whole
/// and the child's owner changes from `struck` to the new root. `merge_one`
/// (`link.rs` 526-533) writes the absorbed root's offset from the difference of
/// the two group positions conjugated by the parent's rotation and gives it the
/// parent's own group position, so the child's **world** pose is the one it had
/// and no body below has to move.
///
/// **Why the witness is the schedule's mark and not a delivery.** `commit_link`
/// ends on `mark_physics_dirty(&mut runtime.physics_dirty, root, PhysicsDirty::Flags)`
/// (`stored_scene.rs` 7422), so the link marks its own new root and the next pass
/// visits that root whether or not anything schedules it — the code the review read
/// would have come home through that mark too, and a case that counted deliveries
/// would not have told the two apart. [`cs_scheduled`] spends the map before it
/// runs the schedule, so the mark below is the schedule's alone; on the reviewed
/// code nothing schedules the new root at all and the map this reads is empty.
///
/// **The last stage is the retry paying it.** One ordinary handoff after the link:
/// the schedule marks the new root, the pass re-derives the merged group under
/// that root, the child travels in the gate batch with the set's own locals
/// appended to it, and the worker answers. The set emptying is that answer, and it
/// is the only one readable from here — no gate field is readable off the worker,
/// and a rig with nothing falling on it owes no delivery.
#[test]
fn a_child_linked_into_another_root_before_the_retry_is_found_by_that_root() {
    let root_item = cs_item(CS_DETACHED_ROOT_UUID);
    let child_item = cs_item(CS_DETACHED_CHILD_UUID);
    let (physics, mut scene, _thread, runtime) = cs_detached_rig(vec![
        cs_weld(
            &[CS_DETACHED_ROOT_UUID, CS_DETACHED_CHILD_UUID],
            CS_STUCK_AT,
            false,
            &[Some(root_item), Some(child_item)],
        ),
        cs_weld(&[CS_LINKED_INTO_UUID], CS_LINKED_INTO_AT, false, &[None]),
    ]);
    let struck = cs_local(&scene, CS_DETACHED_ROOT_UUID);
    let child = cs_local(&scene, CS_DETACHED_CHILD_UUID);
    let into = cs_local(&scene, CS_LINKED_INTO_UUID);
    assert_ne!(
        into, struck,
        "the two roots are one local, so `link_objects` takes the child whose root is the \
         parent's for a no-op (`link.rs` 434) and the case links nothing"
    );
    assert!(
        physics.scene_prim_state(child).expect("the read").is_some(),
        "the child is not in the worker's scene, so the refused batch below has no body to \
         leave standing at the gate the word was to move it to"
    );
    assert!(
        physics.scene_prim_state(into).expect("the read").is_some(),
        "the root the child is linked into is not in the worker's scene, so the merged group \
         the retry re-derives under it places a body the refusal never had to leave standing"
    );
    assert!(
        !cs_recorded_gate(&scene, child),
        "the child's gate is not the store's `hassound` half alone, so the word below moves \
         no gate and the retry re-sends a gate the worker already held"
    );

    // ── The word, and no handoff between it and the refusal ────────────────────
    runtime.mark(SessionId::Item(child_item), 0);
    runtime.publish_subscription(
        SessionId::Item(child_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    assert_ne!(
        runtime.subscription_mask(&[child_item]),
        0,
        "the publication stored nothing, so no mark stood under the item and the word moved \
         no gate"
    );

    // ── The queue is filled for that handoff ───────────────────────────────────
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert_eq!(
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![child],
        "the refused gate batch left {:?} uncertain and not the child alone, so either a \
         descriptor moved and `remove` is not empty or the batch carried a gate nothing asked \
         for, and this case is about one child under one root",
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );

    // ── The viewer links the pair into another root ────────────────────────────
    scene.link_objects(Uuid::from_u128(CS_OWNER), into, &[child]);
    assert_eq!(
        scene
            .objects
            .describe(child)
            .map(|facts| facts.root_local_id),
        Some(into),
        "the child still answers a root that is not the one it was linked into, so \
         `link_objects` returned at one of its six gates (frame.rs 42477-42524) -- the parent \
         unseen, the agent unallowed, the two owners not one, the group unresolvable or the \
         capacity refused -- and the case measures a root that never changed"
    );

    // ── The schedule's mark, the link's own spent before it ────────────────────
    assert_eq!(
        cs_scheduled(&mut scene),
        vec![into],
        "the schedule did not mark the root that owns the child now, so the retry is owed by \
         the root the child belonged to at the refusal and not by the one it belongs to: a \
         list written on the way out of a refusal cannot see a root change",
    );

    // ── The retry pays it ──────────────────────────────────────────────────────
    hand_to_physics(&physics, &mut scene);
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the retry ran under the new root and {} local(s) still stand uncertain: {:?}, so the \
         gate the word asked for never reached the body the link left standing under the root \
         that owns it now",
        scene.physics_gate_uncertain.len(),
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
    assert!(
        cs_recorded_gate(&scene, child),
        "the record does not claim the gate the script wants for the child after the retry, \
         so the set emptied over a claim the worker never answered"
    );

    // ── The residue the link leaves beside it ─────────────────────────────────
    //
    // `physics_placed` is keyed by root, `commit_link` marks only the root the
    // child was linked **into** (`stored_scene.rs` 7422), and `struck` is a
    // member by then, so nothing visits the old root again and its entry stands
    // for the life of the region naming a part it no longer owns at the gate it
    // was placed with — which the record's other entry now contradicts. It is not
    // this case's to fix and not this round's: the sit route reads the record by
    // the root part's local (`physics_sit.rs` 300-303) and so never sees it, and
    // the diff compares a root's entry against that root's own descriptors. It is
    // pinned here because it is what makes [`cs_recorded_gate`] read the root and
    // not search, and because a case that witnessed it by accident is worth less
    // than one that says so. `docs/found/Q932.md` carries the figure, the two
    // routes by which it bites, and what would retire it.
    assert!(
        scene.physics_placed.get(&struck).is_some_and(|prims| prims
            .iter()
            .any(|prim| prim.local == child && !prim.wants_contact_events)),
        "the record holds no entry under the root the child stopped belonging to naming it at \
         the gate it was placed with, so either the link retired the old root's bodies from it \
         or that entry was rewritten at the word's gate — and [`cs_recorded_gate`]'s every-entry \
         search had two entries to find and only one of them answered, `HashMap`'s per-process \
         order deciding which: the case reddened at the record assertion on one run of the whole \
         module and passed on a run of it alone, the two differing in nothing the case does",
    );
}

/// A root deleted before the retry takes its local out of the set and names no
/// root for it, and the local that survives is still found (Q932, the manager's
/// third case).
///
/// **The rule's third exit.** `describe` answers `None` for a part the scene no
/// longer holds, and [`schedule_uncertain_roots`] reads that as a local whose part
/// has left the scene: it leaves the set through `gate_became_confirmed`, beside
/// the worker's answer and the gone worker, and names no root for it. Without the
/// exit the set would hold a local nothing can ever answer for and the root that
/// owned it would be marked on every handoff for the life of the region — the
/// unbounded retry the set's own bound paragraph in `scene_state.rs` names.
///
/// **The rig is the reviewed one, and the deletion lands between the refusal and
/// the retry.** `remove_group` is the one door a group leaves the scene by
/// (`stored_scene.rs` 12682-12690: a delete, a take, a return, a group that
/// crosses, an attachment detached and an avatar that leaves with its attachments
/// all retire the group here), and it marks the root it retires — which is why
/// [`cs_scheduled`] spends the map before it runs the schedule and what comes back
/// is the schedule's and not the deletion's.
///
/// **Two witnesses, and the second is the one that costs.** The deleted root's
/// local leaves and names no root; the child, which the delink left owning itself,
/// is still there and still marked. A schedule that dropped the whole set on one
/// `None`, or that answered `None` by confirming the local and skipping the rest of
/// the pass, reddens on the second. The last stage is the retry paying it: one
/// ordinary handoff, the child's gate re-sent under its own root, and the set
/// emptying on the worker's answer rather than on the deletion.
#[test]
fn a_root_deleted_before_the_retry_leaves_its_local_and_names_no_root() {
    let root_item = cs_item(CS_DETACHED_ROOT_UUID);
    let child_item = cs_item(CS_DETACHED_CHILD_UUID);
    let (physics, mut scene, _thread, runtime) = cs_detached_rig(vec![cs_weld(
        &[CS_DETACHED_ROOT_UUID, CS_DETACHED_CHILD_UUID],
        CS_STUCK_AT,
        false,
        &[Some(root_item), Some(child_item)],
    )]);
    let struck = cs_local(&scene, CS_DETACHED_ROOT_UUID);
    let child = cs_local(&scene, CS_DETACHED_CHILD_UUID);
    assert!(
        physics.scene_prim_state(child).expect("the read").is_some(),
        "the child is not in the worker's scene, so the refusal below has no body to leave \
         standing at the gate the word was to move it to"
    );

    // ── The word, the delink, and the queue filled for that handoff ────────────
    runtime.mark(SessionId::Item(child_item), 0);
    runtime.publish_subscription(
        SessionId::Item(child_item),
        cs_bit(ObjectEvent::CollisionStart),
    );
    assert_ne!(
        runtime.subscription_mask(&[child_item]),
        0,
        "the publication stored nothing, so no mark stood under the item and the word moved \
         no gate"
    );
    assert_eq!(
        scene.scene_call(
            &cs_break_link_call(struck, root_item, 2),
            None,
            Some(&physics)
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the delink did not answer the core's void, so the root below is a linkset root with \
         a child still in it and the deletion would take both parts at once"
    );
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert_eq!(
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![struck, child],
        "the refused replacement left {:?} uncertain and not both parts of the pair, so the \
         deletion below has one local to take and the case measures a root that was never \
         scheduled",
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );

    // ── The root is deleted, between the refusal and the retry ─────────────────
    assert!(
        scene.objects.remove_group(struck),
        "the store held no group under the root the delink broke, so the deletion ran nothing \
         and the case measures a local leaving a set nothing touched"
    );
    assert!(
        scene.objects.describe(struck).is_none(),
        "the deleted root still answers facts, so the schedule would name it as the owner of \
         a local the scene no longer holds and the third exit never fires"
    );
    assert_eq!(
        scene
            .objects
            .describe(child)
            .map(|facts| facts.root_local_id),
        Some(child),
        "the deletion took the child with the root it was delinked from, so the set has no \
         local left to keep and the case measures a deletion of the whole region"
    );

    // ── The schedule names the survivor and no root for the deleted local ──────
    assert_eq!(
        cs_scheduled(&mut scene),
        vec![child],
        "the schedule did not mark the child alone: a local whose part is gone names no root, \
         and a local the deletion did not take names the root that owns it now",
    );
    assert_eq!(
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![child],
        "the deleted local is still in the set after the schedule ran over it, so the third \
         exit never fired and the frame visits a root the scene no longer holds",
    );

    // ── The retry pays it, and the set empties on the worker's answer ──────────
    hand_to_physics(&physics, &mut scene);
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the retry ran under the child's own root and {} local(s) still stand uncertain: {:?}, \
         so the gate the word asked for never reached the body the refusal left standing",
        scene.physics_gate_uncertain.len(),
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
}

/// A schedule marks each owning root **once**, and a root that owns no uncertain
/// local is not marked at all (Q932, the manager's "no busy work", which the
/// ruling asks a test to count).
///
/// **The bound is the set's own and not a new one.** The schedule raises at most
/// one mark per distinct root owning an uncertain local, so the count is bounded by
/// the set, which `physics.scene-bodies` bounds on **bodies**; nothing is dropped to
/// fit, and a root that does not fit stays in the set for the next handoff. The old
/// list had no such shape: it could name a root twice, and it could name a root
/// every part of which the worker had already answered — the burn the conjunct at
/// the equality skip existed for, which the set now excludes by construction, a root
/// being scheduled only while it owns a local.
///
/// **The count, and the rig that makes it one.** Two parts of one linkset, both
/// scripted and both carrying the word: one refused batch leaves **two** locals
/// under **one** root, and the mark is one. The dedup is the `scheduled` set in the
/// schedule and not the map's own key, so a schedule that pushed once per local
/// would mark the same root twice and the count below would read two.
///
/// **The second half is the same rig with nothing uncertain.** The stage before the
/// words and the stage after the retry are the same scene and the same roots, and
/// both answer no mark: the first because the set is empty and the schedule returns
/// at its head, the second because the worker answered and the set emptied. An
/// object with nothing uncertain is not scheduled, and the count says so twice over
/// one rig rather than once over two.
#[test]
fn a_scheduled_retry_marks_each_owning_root_once_and_nothing_else() {
    let root_item = cs_item(CS_COUNTED_ROOT_UUID);
    let child_item = cs_item(CS_COUNTED_CHILD_UUID);
    let (physics, mut scene, _thread, runtime) = cs_detached_rig(vec![cs_weld(
        &[CS_COUNTED_ROOT_UUID, CS_COUNTED_CHILD_UUID],
        CS_STUCK_AT,
        false,
        &[Some(root_item), Some(child_item)],
    )]);
    let struck = cs_local(&scene, CS_COUNTED_ROOT_UUID);
    let child = cs_local(&scene, CS_COUNTED_CHILD_UUID);
    assert_ne!(
        child, struck,
        "the two parts are one local, so the refused batch carries one entry and the count \
         below is one mark over one local rather than one mark over two",
    );

    // ── Nothing uncertain anywhere, so nothing marked ──────────────────────────
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the stage placed the pair and left {:?} uncertain, so a rig that arrived with a set \
         is a rig whose first schedule is not the empty one the count starts from",
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
    assert!(
        cs_scheduled(&mut scene).is_empty(),
        "the schedule marked a root over an empty set, so the count below counts marks the \
         set never owed and the no-busy-work half of this case is vacuous",
    );

    // ── Two words, one refused batch, two locals under one root ────────────────
    for item in [root_item, child_item] {
        runtime.mark(SessionId::Item(item), 0);
        runtime.publish_subscription(SessionId::Item(item), cs_bit(ObjectEvent::CollisionStart));
    }
    assert_eq!(
        runtime.subscription_mask(&[root_item, child_item]),
        cs_bit(ObjectEvent::CollisionStart),
        "the two publications did not store the one bit each, so one of the two gates below \
         never moves and the batch carries one entry rather than two",
    );
    cs_refused_handoff(&physics, &mut scene, CS_WAIT);
    assert_eq!(
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![struck, child],
        "the refused batch left {:?} uncertain and not both parts of the linkset, so the \
         count below is one mark over one local and not one mark over two",
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
    let marked = cs_scheduled(&mut scene);
    assert_eq!(
        marked,
        vec![struck],
        "the schedule marked {marked:?} and not the one root that owns both of its locals: \
         the count is per root and not per local, and a root pushed once per local is pushed \
         twice",
    );

    // ── The retry pays it, and the same rig marks nothing again ────────────────
    hand_to_physics(&physics, &mut scene);
    assert!(
        scene.physics_gate_uncertain.is_empty(),
        "the retry ran and {} local(s) of the batch still stand uncertain: {:?}, so the mark \
         this case counted is a mark the frame raises every handoff for as long as the claim \
         stands",
        scene.physics_gate_uncertain.len(),
        scene
            .physics_gate_uncertain
            .iter()
            .copied()
            .collect::<Vec<_>>(),
    );
    assert!(
        cs_scheduled(&mut scene).is_empty(),
        "the schedule marked a root after the worker answered every local of the batch, so a \
         root is scheduled while it owns a local and not because it ever did",
    );
}
