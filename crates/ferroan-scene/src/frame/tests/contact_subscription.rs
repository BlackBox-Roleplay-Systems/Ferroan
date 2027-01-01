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
use ferroan_scripting::{RanEvent, RegionNote, ScriptThread, SessionId, StartRouting};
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
    // before the start answers (`thread.rs` 10055 at Pin10), so this is the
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
/// `run.rs`'s `subscription_only` branch exists for one reason and its own
/// comment says it: the fall-through below it removes the bodies and places them
/// again, and a placement gives a body **the stored pose**. For the two static
/// parts the worker tests below drive, that is the same pose they already stand
/// at, so removing the branch leaves both green and nothing in the item
/// distinguishes the in-place flip from the fall-through. This case is the one
/// that does. Its part is physical, so the worker moves it and the store does
/// not follow — the divergence `a_falling_collider_reports_its_actors_position_and_velocity`
/// measures for a detect record — and its gate is down until a word arrives, so
/// the flip has somewhere to go. With the branch the body keeps the pose the
/// fall left it at; without it the body is recreated at 40 m and the case
/// reddens on the pair of assertions below.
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

    // The flip, mid-flight: the word a start publishes (`thread.rs` 10055) or a
    // state change moves (`thread.rs` 4872), the refresh marks the root and the
    // sync re-derives it. One pass, as `hand_to_physics` runs it.
    runtime.mark(SessionId::Item(item), 0);
    runtime.publish_subscription(
        SessionId::Item(item),
        cs_bit(ObjectEvent::CollisionStart),
    );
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
/// shared runtime (`frame.rs` 27977 and `scene_detected_pose.rs` 63-71) — the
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
