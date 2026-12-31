// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The two avatars' packets from a Ferroan `parcel-hide` run against the C#
//! capture in `fixtures/parcel-hide/parcel-hide.cap`: full `ObjectUpdate`,
//! `AvatarAppearance`, `KillObject` and `AvatarAnimation`.
//!
//! Both captures must re-encode as they are before anything is read from
//! them. The capture does not record which viewer a datagram went to. The
//! hidden avatar is the east account. Each avatar has two full updates at
//! the login (its own viewer, and the other one: the hide sends the full
//! update and then the kill). The west avatar then walks the border: the
//! walk-in shows the east avatar to the west viewer (`SendViewTo`), adding
//! a third full, its appearance and its current animation state, and the
//! walk-out kills the east avatar for the west viewer. The west avatar's
//! login appearance goes to both viewers.
//!
//! The animation packs past each avatar's login `STAND` sequence 1 are the
//! states that avatar passed through, and only that one pack is compared byte
//! for byte. Both avatars drop from z = 30 onto terrain at about 8 m, so the
//! number of them follows the engine: the capture's BasicPhysicsActor never
//! writes `Velocity` or `IsColliding` (`BasicPhysicsActor.cs` 90, 170), its
//! fall gate never opens (`ScenePresenceAnimator.cs` 406-419) and each avatar
//! sends `STAND` alone, while a character engine reports both and sends
//! `FALLDOWN`, the landing state and `STAND` (`ScenePresenceAnimator.cs`
//! 494-530) on top of the border walk's own. [`traffic`] reads the shape each
//! side produced. Ferroan sends three kills of the east local id
//! (the hide, the walk-out and the logout). C# can also send that kill to
//! the leaving viewer (TB87), so its count may be higher. A kill of the west
//! avatar fails the Ferroan side.
//!
//! The full-update bodies match with the local id, the region's time dilation,
//! the collision plane and the avatar's whole position folded, and [`masked_full`]
//! states what each fold is for. The position is the one Q924 had to add: the
//! pin's characters land on the spawn's X and Y exactly under both BasicPhysics
//! and its own ubODE, and Ferroan's Jolt character creeps 26 mm downhill along
//! the plane it reports, so no C# recording can witness that field. Before the
//! fold [`judge_settle`] bounds each avatar's settled X and Y against its own
//! spawn within the [`SETTLE_BOUND`] the avatars and chat comparisons already
//! use, on the Ferroan side and on the capture alike; the scenario's own
//! two-metre bound on the X and Y the two viewers see still does.

use std::path::Path;

use super::avatars_capture::SETTLE_BOUND;
use ferroan_capture::{Kind, Record, check_udp, redact_records};
use ferroan_protocol::msgs::{AvatarAnimation, AvatarAppearance, KillObject, ObjectUpdate};
use ferroan_protocol::{Msg, PacketFlags, Writer, parse_packet, str_field};
use uuid::Uuid;

/// `PCode.Avatar`.
const PCODE_AVATAR: u8 = 47;
/// The collision plane and the position inside the 76-byte avatar block: the
/// `Vector4` the pin's writer puts at 0..16 (`LLClientView.cs` 7102-7112) and
/// the `Vector3` at 16..28 (7119-7121), the latter's third component alone
/// being Z. Both are the character's own settled state and neither is
/// comparable across the two engines - [`masked_full`] states why, and
/// [`judge_settle`] is what witnesses the horizontal one: every full block's
/// settled X and Y is bounded against its own avatar's spawn before the fold.
const PLANE: std::ops::Range<usize> = 0..16;
const POSITION: std::ops::Range<usize> = 16..28;
/// `Vector4.UnitW`, as the stand-in leaves it.
const UNIT_W: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0x3f];
const RELIABLE_ZERO: u8 = PacketFlags::RELIABLE | PacketFlags::ZEROCODED;
const RELIABLE: u8 = PacketFlags::RELIABLE;

/// The login fulls: each avatar's own viewer, and the other one (the hide
/// sends the full and then the kill). The walk-in show adds a third for the
/// east avatar.
const WEST_FULLS: usize = 2;
const EAST_FULLS: usize = 3;
const WEST_APPEARANCES: usize = 2;
const EAST_APPEARANCES: usize = 2;
/// The animation pack an avatar sends before it has moved: its own login
/// `STAND` sequence 1, one per avatar. It is the only pack both engines send
/// before either physics module has reported a contact or a velocity, so it is
/// the one pack whose body is compared against the capture byte for byte.
const LOGIN_ANIMATIONS: usize = 1;
const FERROAN_KILLS: usize = 3;
/// The six movement states the pin's animator can put in a pack for these two
/// avatars. `ScenePresenceAnimator.cs` 389-429 returns `FALLDOWN` while the
/// character is airborne past `FALL_DELAY` below -3.0 m/s and `STAND` on the
/// ground, and 494-530 returns `STANDUP` over 300f of impact velocity squared,
/// `SOFT_LAND` over 160f and `LAND` below it, each holding for its own
/// `m_animTickLand` before `STAND`; holding AT_POS or AT_NEG on the ground is
/// the Walk state and the stop pack returns to Stand. `UuidGatherer.cs` 132,
/// 153, 155, 192-193 and 210 carry the same six ids the region looks up by
/// name.
const STAND: Uuid = Uuid::from_u128(0x2408fe9e_df1d_1d7d_f4ff_1384fa7b350f);
const WALK: Uuid = Uuid::from_u128(0x6ed24bd8_91aa_4b12_ccc7_c97c857ab4e0);
const FALLDOWN: Uuid = Uuid::from_u128(0x666307d9_a860_572d_6fd4_c3ab8865c094);
const STANDUP: Uuid = Uuid::from_u128(0x3da1d753_028a_5446_24f3_9c9b856d9422);
const LAND: Uuid = Uuid::from_u128(0x7a17b059_12b2_41b1_570a_186368b6aa6f);
const SOFT_LAND: Uuid = Uuid::from_u128(0xf4f00d6e_b9fe_9292_f4cb_0ae06ea58d57);
const MOVEMENT: [Uuid; 6] = [STAND, WALK, FALLDOWN, STANDUP, LAND, SOFT_LAND];
/// The stated bound on the packs past the login one, per avatar and per side.
///
/// The count is not the same on the two servers and is not meant to be. The
/// capture's avatars fall 22 m too - its full updates go from z = 30 to
/// 8.00399971 - but BasicPhysics never writes `BasicPhysicsActor.Velocity`
/// (`BasicPhysicsActor.cs` 170) or `IsColliding` (90), so the pin's fall gate
/// (`ScenePresenceAnimator.cs` 406-419) never opens and the fall adds nothing
/// to either avatar's login `STAND` 1: five lists past the login pack for the
/// west avatar in the capture, all five of them the border walk's, and one for
/// the east. A run under a character engine reports both, so the same fall
/// opens the gate and adds `FALLDOWN`, the landing state and `STAND` with the
/// resends the terse update repeats them in, and the border walk adds its own:
/// ten for the west avatar and four for the east, measured the same on the
/// pin's own ubODE run and on this one. The bound is that observed maximum of
/// ten plus the whole landing sequence counted twice - `FALLDOWN`, the landing
/// state and `STAND`, each sent twice - sixteen in all; an unbounded flood, a
/// per-frame resend or a state outside [`MOVEMENT`] fails the run, and the
/// sequences must run 1..=n with no gaps ([`contiguous_animation_sequences`]).
const TRAFFIC_MAX: usize = 16;

struct Seen {
    flags: u8,
    extra: usize,
    message_body: Vec<u8>,
}

struct Avatar {
    local_id: u32,
    fulls: Vec<Seen>,
    names: Vec<Vec<u8>>,
    /// The 76-byte `ObjectData` column of each full update, kept whole because
    /// the collision plane's rule reads the avatar's own position beside it
    /// (`ScenePresence.cs` 5726-5739).
    blocks: Vec<Vec<u8>>,
    appearances: Vec<Seen>,
    animations: Vec<Seen>,
    lists: Vec<Vec<(Uuid, i32)>>,
}

struct Tally {
    west: Avatar,
    east: Avatar,
    /// Kills whose blocks are only the east local id, local ids zeroed.
    east_kills: Vec<Seen>,
    west_kills: usize,
}

fn body<M: Msg>(message: &M) -> Vec<u8> {
    let mut writer = Writer::new();
    message.encode_body(&mut writer);
    writer.buf
}

fn name_value(first: &str, last: &str) -> Vec<u8> {
    str_field(&format!(
        "FirstName STRING RW SV {first}\nLastName STRING RW SV {last}\nTitle STRING RW SV "
    ))
}

fn masked_full(update: &ObjectUpdate) -> Result<Vec<u8>, String> {
    if update.object_data.len() != 1 {
        return Err("an avatar ObjectUpdate does not carry one block".into());
    }
    let mut update = update.clone();
    // `Scene.TimeDilation` is the physics scene's. The C# capture ran
    // BasicPhysics, which stays at 1. The Ferroan region writes the Jolt
    // window (`JoltScene.NoteDilationSample`), whose ratio drops below 1
    // whenever a heartbeat runs late. It is a timing value, so fold it.
    update.region_data.time_dilation = u16::MAX;
    let block = &mut update.object_data[0];
    if block.object_data.len() != 76 {
        return Err(format!(
            "an avatar ObjectUpdate block is {} bytes, not 76",
            block.object_data.len()
        ));
    }
    block.id = 0;
    // The character's settled state, which the two engines do not share. The
    // plane is each engine's own lowest `CharacterFeet` contact
    // (`ScenePresence.cs` 5726-5739) and
    // [`judged_plane`](super::avatars_capture::judged_plane) states the rule it
    // must satisfy instead of a byte. The position is `presence.OffsetPosition`
    // (`LLClientView.cs` 7049), that is wherever the engine in front of it left
    // the character, and Q924 measured the difference rather than assuming it.
    // The pin's avatars land on the spawn's X and Y exactly - under BasicPhysics
    // in the capture at (64, 128) and (192, 128), and under its own ubODE in a
    // live run at the same two with z 6.9356 and 6.9379 - its capsule carrying
    // `AvatarFriction` (`ODECharacter.cs` 226) and its position being read back
    // off the body at 1165. Ferroan's Jolt character creeps while it settles:
    // the west avatar 26.5 mm to x 63.97354 on a plane whose normal is
    // (-0.12735, 0.00102777, 0.991857), the east 26.4 mm to x 192.02644 on one
    // whose normal is (0.126491, 0.000999092, 0.991967), each slide along its
    // own plane's downhill horizontal, and both inside the settle bound
    // [`judge_settle`] puts on each avatar's settled X and Y before this fold.
    // No C# recording can witness that slide, so the field is folded and the
    // difference named here and in the report line rather than fitted to.
    block.object_data[PLANE].copy_from_slice(&UNIT_W);
    block.object_data[POSITION].fill(0);
    Ok(body(&update))
}

/// The two harness accounts' spawns as the bot's scenario puts them
/// (`tools/bot/src/scenario/parcel_hide.rs` 41-42), each one the X and Y
/// [`judge_settle`] bounds that avatar's settled position against before
/// [`masked_full`] folds it.
const WEST_SPAWN: [f32; 2] = [64.0, 128.0];
const EAST_SPAWN: [f32; 2] = [192.0, 128.0];

/// The little-endian `f32` an avatar block carries at `from`, or `None` when
/// the block is too short to hold one. [`masked_full`] refuses a block that is
/// not 76 bytes right after this reads it, so `None` here is never a refusal
/// this bound has to make itself.
fn block_float(object_data: &[u8], from: usize) -> Option<f32> {
    object_data
        .get(from..from + 4)
        .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        .map(f32::from_le_bytes)
}

/// One full avatar block's settled X and Y against that avatar's own spawn:
/// the bound beside the fold [`masked_full`] makes. The scenario's two-metre
/// bound in the bot (`tools/bot/src/scenario/parcel_hide.rs` 292) judges what
/// the two viewers see; this judges every full block's own settled position,
/// within the one [`SETTLE_BOUND`] the avatars and chat comparisons use, on
/// the Ferroan side and on the capture alike.
fn judge_settle(side: &str, object_data: &[u8], spawn: [f32; 2]) -> Result<(), String> {
    for (axis, from, target) in [
        ("X", POSITION.start, spawn[0]),
        ("Y", POSITION.start + 4, spawn[1]),
    ] {
        let Some(value) = block_float(object_data, from) else {
            continue;
        };
        let drift = value - target;
        if drift.abs() > SETTLE_BOUND {
            return Err(format!(
                "{side}'s avatar settled at {axis} {value}, {drift:+} m from its own {target} \
                 spawn: outside the {SETTLE_BOUND} m bound on each axis, whose reason is the \
                 26 mm the worst measured settle crept (entry 028)",
            ));
        }
    }
    Ok(())
}

/// Move every animation sequence number but 1 by one offset for the capture.
/// C# starts the others from a clock. A new set's 1 stays 1.
///
/// The offset is per agent, not per capture. `ScenePresenceAnimator` numbers
/// each avatar's states from its own `Environment.TickCount` reads
/// (`ScenePresenceAnimator.cs` 411, 505, 512, 526), and the two harness
/// accounts log in seconds apart, so a capture-wide minimum maps one agent's
/// pack onto a number the other agent never issued. The committed capture has
/// only one such agent - BasicPhysics never leaves the login `STAND` 1, so its
/// east avatar carries no number to normalize and its base is 0 - while a run
/// under a character engine gives both.
fn animation_base(records: &[Record], agent: Uuid) -> i32 {
    let mut base = None;
    for record in records.iter().filter(|record| record.kind == Kind::UdpOut) {
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if packet.id != AvatarAnimation::ID || packet.flags & PacketFlags::RESENT != 0 {
            continue;
        }
        let Ok(message) = packet.decode::<AvatarAnimation>() else {
            continue;
        };
        if message.sender.id != agent {
            continue;
        }
        for block in &message.animation_list {
            if block.anim_sequence_id != 1 {
                base = Some(base.unwrap_or(i32::MAX).min(block.anim_sequence_id));
            }
        }
    }
    base.unwrap_or(0)
}

fn tally(records: &[Record], west_id: Uuid, east_id: Uuid, side: &str) -> Result<Tally, String> {
    let agents = [west_id, east_id];
    let west_base = animation_base(records, west_id);
    let east_base = animation_base(records, east_id);
    let mut west_fulls = Vec::new();
    let mut east_fulls = Vec::new();
    let mut west_looks = Vec::new();
    let mut east_looks = Vec::new();
    let mut west_anims = Vec::new();
    let mut east_anims = Vec::new();
    let mut kills = Vec::new();
    for record in records.iter().filter(|record| record.kind == Kind::UdpOut) {
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if packet.flags & PacketFlags::RESENT != 0 {
            continue;
        }
        if packet.id == ObjectUpdate::ID {
            let message = packet
                .decode::<ObjectUpdate>()
                .map_err(|_| "an ObjectUpdate did not decode".to_string())?;
            if message.object_data.len() != 1 || message.object_data[0].p_code != PCODE_AVATAR {
                continue;
            }
            let id = message.object_data[0].full_id;
            let spawn = if id == west_id {
                Some(WEST_SPAWN)
            } else if id == east_id {
                Some(EAST_SPAWN)
            } else {
                None
            };
            if let Some(spawn) = spawn {
                judge_settle(side, &message.object_data[0].object_data, spawn)?;
            }
            let seen = Seen {
                flags: packet.flags,
                extra: packet.extra.len(),
                message_body: masked_full(&message)?,
            };
            let name = message.object_data[0].name_value.clone();
            let block = message.object_data[0].object_data.clone();
            let local_id = message.object_data[0].id;
            if id == west_id {
                west_fulls.push((seen, name, block, local_id));
            } else if id == east_id {
                east_fulls.push((seen, name, block, local_id));
            }
        } else if packet.id == AvatarAppearance::ID {
            let message = packet
                .decode::<AvatarAppearance>()
                .map_err(|_| "an AvatarAppearance did not decode".to_string())?;
            let seen = Seen {
                flags: packet.flags,
                extra: packet.extra.len(),
                message_body: body(&message),
            };
            if message.sender.id == west_id {
                west_looks.push(seen);
            } else if message.sender.id == east_id {
                east_looks.push(seen);
            }
        } else if packet.id == AvatarAnimation::ID {
            let mut message = packet
                .decode::<AvatarAnimation>()
                .map_err(|_| "an AvatarAnimation did not decode".to_string())?;
            if !agents.contains(&message.sender.id) {
                continue;
            }
            for block in &mut message.animation_list {
                if block.anim_sequence_id != 1 {
                    let base = if message.sender.id == west_id {
                        west_base
                    } else {
                        east_base
                    };
                    block.anim_sequence_id =
                        block.anim_sequence_id.wrapping_sub(base).wrapping_add(2);
                }
            }
            let list = message
                .animation_list
                .iter()
                .map(|block| (block.anim_id, block.anim_sequence_id))
                .collect();
            let seen = Seen {
                flags: packet.flags,
                extra: packet.extra.len(),
                message_body: body(&message),
            };
            if message.sender.id == west_id {
                west_anims.push((seen, list));
            } else {
                east_anims.push((seen, list));
            }
        } else if packet.id == KillObject::ID {
            let message = packet
                .decode::<KillObject>()
                .map_err(|_| "a KillObject did not decode".to_string())?;
            kills.push((packet.flags, message));
        }
    }
    let west = avatar("west", west_fulls, west_looks, west_anims)?;
    let east = avatar("east", east_fulls, east_looks, east_anims)?;
    if west.local_id == east.local_id {
        return Err("the two avatars share a local id".into());
    }
    let mut east_kills = Vec::new();
    let mut west_kills = 0;
    for (flags, mut message) in kills {
        let ids: Vec<u32> = message.object_data.iter().map(|block| block.id).collect();
        if ids.contains(&west.local_id) {
            west_kills += 1;
        }
        if ids.contains(&east.local_id) {
            for block in &mut message.object_data {
                block.id = 0;
            }
            east_kills.push(Seen {
                flags,
                extra: 0,
                message_body: body(&message),
            });
        }
    }
    Ok(Tally {
        west,
        east,
        east_kills,
        west_kills,
    })
}

fn avatar(
    side: &str,
    fulls: Vec<(Seen, Vec<u8>, Vec<u8>, u32)>,
    appearances: Vec<Seen>,
    animations: Vec<(Seen, Vec<(Uuid, i32)>)>,
) -> Result<Avatar, String> {
    if fulls.is_empty() {
        return Err(format!(
            "the capture has no full update for the {side} avatar"
        ));
    }
    let local_id = fulls[0].3;
    if fulls.iter().any(|(_, _, _, id)| *id != local_id) {
        return Err(format!(
            "the {side} avatar's full updates carry different local ids"
        ));
    }
    let mut names = Vec::new();
    let mut blocks = Vec::new();
    let mut kept = Vec::new();
    for (seen, name, block, _) in fulls {
        names.push(name);
        blocks.push(block);
        kept.push(seen);
    }
    let (animations, lists): (Vec<_>, Vec<_>) = animations.into_iter().unzip();
    Ok(Avatar {
        local_id,
        fulls: kept,
        names,
        blocks,
        appearances,
        animations,
        lists,
    })
}

/// Every packet on both sides equals the first C# body. A capture does not
/// record which viewer it went to, and these packets are the same bytes to
/// either viewer once the local id, the collision plane, the avatar's position
/// and the region's time dilation are masked.
fn same_bodies(label: &str, live: &[Seen], reference: &[Seen]) -> Result<(), String> {
    if live.len() != reference.len() || reference.is_empty() {
        return Err(format!(
            "{label}: Ferroan sent {}, the C# capture has {}",
            live.len(),
            reference.len()
        ));
    }
    let flags = reference[0].flags & 0xc0;
    let body = &reference[0].message_body;
    if reference
        .iter()
        .any(|seen| seen.flags & 0xc0 != flags || &seen.message_body != body)
    {
        return Err(format!("the C# capture has more than one {label} body"));
    }
    if live
        .iter()
        .any(|seen| seen.flags & 0xc0 != flags || &seen.message_body != body)
    {
        return Err(format!("{label} differs from the C# capture"));
    }
    Ok(())
}

fn require_header(label: &str, seen: &[Seen], flags: u8) -> Result<(), String> {
    if let Some(seen) = seen.iter().find(|seen| seen.flags & 0xc0 != flags) {
        return Err(format!(
            "{label} header is {:#04x}, not {flags:#04x}",
            seen.flags & 0xc0
        ));
    }
    Ok(())
}

/// One avatar's packs past its login `STAND` 1: every list a numbered state
/// from [`MOVEMENT`], the count inside [`TRAFFIC_MAX`], and the last one the
/// resting `STAND`. `walks` adds the demand that this avatar actually moved -
/// the west one walks the border, the east one never leaves its parcel - so a
/// run that never drove its avatar fails on that alone.
///
/// The count is read per side and not across the two servers, because the
/// engine decides how much of it there is: the capture's avatars fall 22 m and
/// send `STAND` alone, since BasicPhysics leaves `IsColliding` and `Velocity`
/// unwritten and the pin's fall gate therefore never opens
/// (`BasicPhysicsActor.cs` 90, 170; `ScenePresenceAnimator.cs` 406-419), while a
/// character engine reports both and adds `FALLDOWN`, the landing state and
/// `STAND` (`ScenePresenceAnimator.cs` 494-530). The border walk's packs follow
/// each side's frame timing on top of that. What is compared is the shape each
/// side's own animator produced for the drop and the walk it was given.
fn traffic(side: &str, lists: &[Vec<(Uuid, i32)>], walks: bool) -> Result<(), String> {
    if lists.is_empty() {
        return Err(format!(
            "{side} sent no animation pack past its login STAND 1"
        ));
    }
    if lists.len() > TRAFFIC_MAX {
        return Err(format!(
            "{side}'s traffic past the login pack has {} animation lists, past the stated bound of {TRAFFIC_MAX}",
            lists.len()
        ));
    }
    if walks && !lists.iter().flatten().any(|(id, _)| *id == WALK) {
        return Err(format!(
            "{side} has no WALK animation pack in its traffic {lists:?}"
        ));
    }
    if let Some(list) = lists.iter().find(|list| {
        list.is_empty()
            || list
                .iter()
                .any(|(id, sequence)| !MOVEMENT.contains(id) || *sequence < 1)
    }) {
        return Err(format!(
            "{side}'s traffic past the login pack is not a numbered movement state: {list:?}"
        ));
    }
    match lists.last() {
        Some(list) if list.len() == 1 && list[0].0 == STAND => Ok(()),
        other => Err(format!(
            "{side}'s last animation pack past the login one is {other:?}, not a resting STAND"
        )),
    }
}

/// One avatar's animation sequences run 1..=n with no gaps. The normalization
/// maps each agent's smallest non-1 sequence to 2 and every new movement state
/// increments it, so a gap means dropped or duplicated packs rather than
/// timing.
fn contiguous_animation_sequences(side: &str, lists: &[Vec<(Uuid, i32)>]) -> Result<(), String> {
    let mut sequences: Vec<i32> = lists
        .iter()
        .flatten()
        .map(|(_, sequence)| *sequence)
        .collect();
    sequences.sort_unstable();
    sequences.dedup();
    for (position, sequence) in sequences.iter().enumerate() {
        let Ok(want) = i32::try_from(position + 1) else {
            return Err(format!(
                "{side}'s animation sequences {sequences:?} are too long to check"
            ));
        };
        if *sequence != want {
            return Err(format!(
                "{side}'s animation sequences {sequences:?} have gaps; they must run 1..={} with no gaps",
                sequences.len()
            ));
        }
    }
    Ok(())
}

/// Ferroan's packets for the two harness avatars against the C# capture.
///
/// `physics` is the run's own selection, and it decides which collision-plane
/// shape is a bug, through
/// [`judged_plane`](super::avatars_capture::judged_plane). A run whose log
/// named the other owner is refused before this is reached, at
/// [`require_pose_owner`](crate::live::require_pose_owner), so the selection and
/// the engine that ran cannot disagree here.
pub(super) fn compare(
    directory: &Path,
    physics: crate::live_args::Physics,
) -> Result<String, String> {
    let live = super::login_capture::records(&directory.join("capture-udp.cap"))?;
    check_udp(&live).map_err(|error| format!("the Ferroan capture: {error}"))?;
    let fixture = super::login_capture::records(
        &crate::repo_root().join("fixtures/parcel-hide/parcel-hide.cap"),
    )?;
    check_udp(&fixture).map_err(|error| format!("the C# capture: {error}"))?;
    let west_id = Uuid::parse_str(crate::live::ESTATE_OWNER)
        .map_err(|_| "estate owner is not a uuid".to_string())?;
    let east_id = Uuid::parse_str(crate::live::CHAT_USER)
        .map_err(|_| "chat user is not a uuid".to_string())?;
    let raw = tally(&live, west_id, east_id, "Ferroan")?;
    let redacted = redact_records(&live).map_err(|error| error.to_string())?;
    let redacted = tally(&redacted, west_id, east_id, "Ferroan")?;
    let csharp = tally(&fixture, west_id, east_id, "the C# capture")?;
    if redacted.west.fulls.len() != raw.west.fulls.len()
        || redacted.east.fulls.len() != raw.east.fulls.len()
    {
        return Err("redaction changed which avatar updates the run holds".into());
    }
    let mut measured_planes = 0usize;
    for (side, avatar, names) in [
        ("west", &raw.west, ("Test", "User")),
        ("east", &raw.east, ("Chat", "Bot")),
    ] {
        let want = name_value(names.0, names.1);
        if avatar.names.iter().any(|name| name != &want) {
            return Err(format!(
                "an avatar ObjectUpdate does not name the {side} harness account"
            ));
        }
        for block in &avatar.blocks {
            measured_planes += usize::from(super::avatars_capture::judged_plane(block, physics)?);
        }
    }
    // A run whose selection resolves to a character engine has to show one. No
    // single block owes a measurement - the two login fulls go out before
    // either avatar has touched anything, and a crossed avatar is put back to
    // `Vector4.UnitW` - but the run does: both avatars drop from z = 30 onto
    // terrain at about 8 m, so an engine that answered no contact for either of
    // them over a whole login, a fall and a border walk would be a region with
    // no physics module wearing the characters' line.
    if !physics.is_basic() && measured_planes == 0 {
        return Err(format!(
            "no avatar ObjectUpdate in this {} run carries a collision plane, so the engine the \
             run's log named reported no contact for either avatar over the drop this scenario \
             makes",
            physics.label()
        ));
    }
    require_header(
        "an avatar ObjectUpdate",
        &redacted.west.fulls,
        RELIABLE_ZERO,
    )?;
    require_header(
        "an avatar ObjectUpdate",
        &redacted.east.fulls,
        RELIABLE_ZERO,
    )?;
    require_header(
        "an AvatarAppearance",
        &redacted.west.appearances,
        RELIABLE_ZERO,
    )?;
    require_header(
        "an AvatarAppearance",
        &redacted.east.appearances,
        RELIABLE_ZERO,
    )?;
    require_header("a KillObject", &redacted.east_kills, RELIABLE)?;
    if redacted
        .west
        .animations
        .iter()
        .chain(&redacted.east.animations)
        .any(|seen| seen.flags & 0xf0 != RELIABLE || seen.extra != 0)
    {
        return Err("an AvatarAnimation header is not reliable, unencoded and plain".into());
    }
    same_bodies(
        "west full updates",
        &redacted.west.fulls,
        &csharp.west.fulls,
    )?;
    same_bodies(
        "east full updates",
        &redacted.east.fulls,
        &csharp.east.fulls,
    )?;
    same_bodies(
        "west appearances",
        &redacted.west.appearances,
        &csharp.west.appearances,
    )?;
    same_bodies(
        "east appearances",
        &redacted.east.appearances,
        &csharp.east.appearances,
    )?;
    if redacted.west.fulls.len() != WEST_FULLS || redacted.east.fulls.len() != EAST_FULLS {
        return Err(format!(
            "full updates are west {} and east {}, not {WEST_FULLS} and {EAST_FULLS}",
            redacted.west.fulls.len(),
            redacted.east.fulls.len()
        ));
    }
    if redacted.west.appearances.len() != WEST_APPEARANCES
        || redacted.east.appearances.len() != EAST_APPEARANCES
    {
        return Err(format!(
            "appearances are west {} and east {}, not {WEST_APPEARANCES} and {EAST_APPEARANCES}",
            redacted.west.appearances.len(),
            redacted.east.appearances.len()
        ));
    }
    // The animation packs. Each avatar's first is its login `STAND` 1 and its
    // body is compared against the capture; every pack past it is the states
    // that avatar passed through, and their number follows the engine's
    // velocity reporting and each side's frame timing, so it is read per side.
    let stand = vec![(STAND, 1)];
    for (side, live, reference) in [
        ("west", &redacted.west, &csharp.west),
        ("east", &redacted.east, &csharp.east),
    ] {
        if live.animations.len() < LOGIN_ANIMATIONS || reference.animations.len() < LOGIN_ANIMATIONS
        {
            return Err(format!(
                "{side} AvatarAnimation counts are {} and {}, below the {LOGIN_ANIMATIONS} login packs",
                live.animations.len(),
                reference.animations.len()
            ));
        }
        same_bodies(
            &format!("{side} login AvatarAnimation"),
            &live.animations[..LOGIN_ANIMATIONS],
            &reference.animations[..LOGIN_ANIMATIONS],
        )?;
        if live.lists[0] != stand || reference.lists[0] != stand {
            return Err(format!(
                "a {side} login AvatarAnimation is not STAND 1 (Ferroan {:?}, C# {:?})",
                &live.lists[..LOGIN_ANIMATIONS],
                &reference.lists[..LOGIN_ANIMATIONS]
            ));
        }
    }
    traffic(
        "Ferroan west",
        &redacted.west.lists[LOGIN_ANIMATIONS..],
        true,
    )?;
    traffic(
        "the C# capture west",
        &csharp.west.lists[LOGIN_ANIMATIONS..],
        true,
    )?;
    traffic(
        "Ferroan east",
        &redacted.east.lists[LOGIN_ANIMATIONS..],
        false,
    )?;
    traffic(
        "the C# capture east",
        &csharp.east.lists[LOGIN_ANIMATIONS..],
        false,
    )?;
    contiguous_animation_sequences("Ferroan west", &redacted.west.lists)?;
    contiguous_animation_sequences("the C# capture west", &csharp.west.lists)?;
    contiguous_animation_sequences("Ferroan east", &redacted.east.lists)?;
    contiguous_animation_sequences("the C# capture east", &csharp.east.lists)?;
    if redacted.east_kills.len() != FERROAN_KILLS {
        return Err(format!(
            "Ferroan sent {} KillObject(s) for the east avatar, not {FERROAN_KILLS}",
            redacted.east_kills.len()
        ));
    }
    if csharp.east_kills.len() < FERROAN_KILLS {
        return Err(format!(
            "the C# capture has {} KillObject(s) for the east avatar",
            csharp.east_kills.len()
        ));
    }
    let reference = &csharp.east_kills[0];
    for kill in &redacted.east_kills {
        if kill.flags & 0xc0 != reference.flags & 0xc0
            || kill.message_body != reference.message_body
        {
            return Err("a KillObject differs from the C# capture past the local id".into());
        }
    }
    if csharp.east_kills.iter().any(|kill| {
        kill.flags & 0xc0 != reference.flags & 0xc0 || kill.message_body != reference.message_body
    }) {
        return Err("the C# capture's east kills are not the same body".into());
    }
    if redacted.west_kills != 0 {
        return Err(format!(
            "Ferroan killed the west avatar {} time(s)",
            redacted.west_kills
        ));
    }
    let ferroan_west = redacted.west.lists.len() - LOGIN_ANIMATIONS;
    let ferroan_east = redacted.east.lists.len() - LOGIN_ANIMATIONS;
    let csharp_west = csharp.west.lists.len() - LOGIN_ANIMATIONS;
    let csharp_east = csharp.east.lists.len() - LOGIN_ANIMATIONS;
    Ok(format!(
        "parcel-hide bytes: {WEST_FULLS} full ObjectUpdate for the west avatar and {EAST_FULLS} for the east (the login pair and the walk-in show), {WEST_APPEARANCES} AvatarAppearance for the west and {EAST_APPEARANCES} for the east, each avatar's login AvatarAnimation (STAND 1) with {measured_planes} measured collision plane(s) in this {} run and the rest the pin's Vector4.UnitW, and {FERROAN_KILLS} KillObject for the east avatar (the login hide, the walk-out and the logout) match the C# capture with local ids, the collision plane, the avatar's position and the region's time dilation masked (the Jolt window's ratio follows heartbeat timing; the plane and the position are the character's own settled state, which the two engines do not share); the packs past each login one are read per side rather than across the two servers - {ferroan_west} west and {ferroan_east} east lists this run against the capture's {csharp_west} and {csharp_east}, every one a numbered movement state inside the stated bound of {TRAFFIC_MAX}, contiguous, and ending in a resting STAND - because the capture's BasicPhysicsActor never writes Velocity or IsColliding (BasicPhysicsActor.cs 90, 170), so its avatars fall the same 22 m and send STAND alone while a character engine reports both and sends the landing states (ScenePresenceAnimator.cs 406-419, 494-530); known differences: C# can also send the kill to the leaving viewer (TB87, {} kill(s) in the C# capture), and the settled position's own bytes are not comparable - the pin's characters land on the spawn's X and Y under BasicPhysics and under its own ubODE alike (ODECharacter.cs 226, 1165) while Ferroan's Jolt character creeps 26 mm downhill along the plane it reports, which no C# recording can witness; every full block's settled X and Y is judged against its own avatar's spawn within the {SETTLE_BOUND} m settle bound - the one the avatars and chat comparisons use - before the fold, on both the Ferroan and the capture side",
        physics.label(),
        csharp.east_kills.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed C# run: both viewers get each login full update, the
    /// west avatar is shown, the east avatar is hidden, and the border walk
    /// shows the east avatar to the west viewer and kills it on the way out.
    #[test]
    fn the_csharp_capture_hides_the_east_avatar_and_walks_the_border() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/parcel-hide/parcel-hide.cap"),
        )
        .unwrap();
        check_udp(&records).unwrap();
        let west_id = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let east_id = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let found = tally(&records, west_id, east_id, "the C# capture").unwrap();
        assert_eq!(
            (found.west.fulls.len(), found.east.fulls.len()),
            (WEST_FULLS, EAST_FULLS)
        );
        assert_eq!(
            (found.west.appearances.len(), found.east.appearances.len()),
            (WEST_APPEARANCES, EAST_APPEARANCES)
        );
        assert!(found.west.animations.len() > LOGIN_ANIMATIONS);
        assert!(found.east_kills.len() >= FERROAN_KILLS);
        assert_eq!(found.west_kills, 0);
        for seen in found
            .west
            .fulls
            .iter()
            .chain(&found.east.fulls)
            .chain(&found.west.appearances)
            .chain(&found.east.appearances)
        {
            assert_eq!(seen.flags & 0xc0, RELIABLE_ZERO);
        }
        for seen in found.west.animations.iter().chain(&found.east.animations) {
            assert_eq!((seen.flags & 0xf0, seen.extra), (RELIABLE, 0));
        }
        for seen in &found.east_kills {
            assert_eq!(seen.flags & 0xc0, RELIABLE);
            assert_eq!(seen.message_body, found.east_kills[0].message_body);
        }
        // BasicPhysics left both avatars on their login `STAND` 1 for the whole
        // run, so the capture's east avatar has two of them and the west avatar
        // has the second one before the walk's, and neither carries a measured
        // collision plane despite the 22 m drop.
        let stand = vec![(STAND, 1)];
        assert_eq!(found.east.lists, [stand.clone(), stand.clone()]);
        assert_eq!(found.west.lists[0], stand);
        assert_eq!(found.west.lists[1], stand);
        assert_eq!(animation_base(&records, east_id), 0);
        assert!(animation_base(&records, west_id) > 1);
        for block in found.west.blocks.iter().chain(&found.east.blocks) {
            assert_eq!(&block[PLANE], &UNIT_W[..], "the capture's collision plane");
            assert_eq!(
                super::super::avatars_capture::judged_plane(
                    block,
                    crate::live_args::Physics::Shipped
                ),
                Ok(false)
            );
        }
        traffic(
            "the C# capture west",
            &found.west.lists[LOGIN_ANIMATIONS..],
            true,
        )
        .unwrap();
        traffic(
            "the C# capture east",
            &found.east.lists[LOGIN_ANIMATIONS..],
            false,
        )
        .unwrap();
        contiguous_animation_sequences("the C# capture west", &found.west.lists).unwrap();
        contiguous_animation_sequences("the C# capture east", &found.east.lists).unwrap();
    }

    /// The landing sequence a character engine sends for this scenario's drop,
    /// with the resends the terse update repeats each state in, and the border
    /// walk's packs after it. It passes the same read the capture's
    /// `STAND`-only traffic passes.
    #[test]
    fn a_character_engines_landing_traffic_passes_the_same_read() {
        let landing = vec![
            vec![(STAND, 1)],
            vec![(FALLDOWN, 2)],
            vec![(STANDUP, 3)],
            vec![(STANDUP, 3)],
            vec![(STANDUP, 3)],
            vec![(STAND, 4)],
            vec![(STAND, 4)],
        ];
        traffic("Ferroan east", &landing[LOGIN_ANIMATIONS..], false).unwrap();
        contiguous_animation_sequences("Ferroan east", &landing).unwrap();
        let mut walked = landing.clone();
        walked.push(vec![(WALK, 5)]);
        walked.push(vec![(WALK, 5)]);
        walked.push(vec![(STAND, 6)]);
        walked.push(vec![(STAND, 6)]);
        traffic("Ferroan west", &walked[LOGIN_ANIMATIONS..], true).unwrap();
        contiguous_animation_sequences("Ferroan west", &walked).unwrap();
    }

    /// An avatar still in flight, a state the animator does not return for this
    /// scenario, and an empty list all fail the read, as does a flood.
    #[test]
    fn traffic_refuses_a_state_that_is_not_a_movement_state_or_a_flood() {
        let airborne = [vec![(STAND, 1)], vec![(WALK, 2)], vec![(FALLDOWN, 3)]];
        let error = traffic("Ferroan west", &airborne[LOGIN_ANIMATIONS..], true).unwrap_err();
        assert!(error.contains("not a resting STAND"), "{error}");
        // An animation the walker started, which the region does send for
        // `AgentAnimation` but which is not a movement state.
        let started = Uuid::from_u128(0xfe770a50_0000_4000_8000_00000000a001);
        let foreign = [vec![(STAND, 1)], vec![(started, 2)]];
        let error = traffic("Ferroan east", &foreign[LOGIN_ANIMATIONS..], false).unwrap_err();
        assert!(error.contains("not a numbered movement state"), "{error}");
        let empty = [vec![(STAND, 1)], vec![]];
        let error = traffic("Ferroan east", &empty[LOGIN_ANIMATIONS..], false).unwrap_err();
        assert!(error.contains("not a numbered movement state"), "{error}");
        let still = [vec![(STAND, 1)]];
        let error = traffic("Ferroan east", &still[LOGIN_ANIMATIONS..], false).unwrap_err();
        assert!(
            error.contains("no animation pack past its login STAND 1"),
            "{error}"
        );
        let never_walked = [vec![(STAND, 1)], vec![(STAND, 2)]];
        let error = traffic("Ferroan west", &never_walked[LOGIN_ANIMATIONS..], true).unwrap_err();
        assert!(error.contains("no WALK animation pack"), "{error}");
        let flood: Vec<Vec<(Uuid, i32)>> = (0..=TRAFFIC_MAX).map(|_| vec![(WALK, 2)]).collect();
        let error = traffic("Ferroan west", &flood, true).unwrap_err();
        assert!(
            error.contains(&format!("past the stated bound of {TRAFFIC_MAX}")),
            "{error}"
        );
    }

    /// A late heartbeat moves the Jolt ratio off 1. The masked body is the
    /// same, and a change past the masked fields still shows.
    #[test]
    fn the_time_dilation_word_is_folded() {
        use ferroan_protocol::msgs::object_update::{ObjectData, RegionData};
        let update = |time_dilation: u16, crc: u32| ObjectUpdate {
            region_data: RegionData {
                region_handle: 7,
                time_dilation,
            },
            object_data: vec![ObjectData {
                id: 9,
                crc,
                p_code: PCODE_AVATAR,
                object_data: vec![1; 76],
                ..ObjectData::default()
            }],
            ..ObjectUpdate::default()
        };
        let full = masked_full(&update(u16::MAX, 1)).unwrap();
        assert_eq!(masked_full(&update(0xfff0, 1)).unwrap(), full);
        assert_eq!(masked_full(&update(0, 1)).unwrap(), full);
        assert_ne!(masked_full(&update(0xfff0, 2)).unwrap(), full);
    }

    /// The observed walk traffic passes the bound and the contiguity: the
    /// `WALK` 2 and `STAND` 3 pairs over the login `STAND` 1, and a capture cut
    /// before the last pair still reads contiguous.
    #[test]
    fn the_observed_walk_traffic_passes_the_bound_and_contiguity() {
        let walk = vec![
            vec![(WALK, 2)],
            vec![(WALK, 2)],
            vec![(STAND, 3)],
            vec![(STAND, 3)],
        ];
        traffic("Ferroan west", &walk, true).unwrap();
        let mut all = vec![vec![(STAND, 1)]];
        all.extend(walk.iter().cloned());
        contiguous_animation_sequences("Ferroan west", &all).unwrap();
        contiguous_animation_sequences("the C# capture west", &all[..4]).unwrap();
    }

    /// A skipped sequence fails the contiguity even inside the count bound.
    #[test]
    fn skipped_sequences_fail_contiguity() {
        let gapped = vec![
            vec![(WALK, 2)],
            vec![(WALK, 2)],
            vec![(STAND, 4)],
            vec![(STAND, 4)],
        ];
        traffic("Ferroan west", &gapped, true).unwrap();
        let all = vec![
            vec![(STAND, 1)],
            vec![(WALK, 2)],
            vec![(WALK, 2)],
            vec![(STAND, 4)],
            vec![(STAND, 4)],
        ];
        let error = contiguous_animation_sequences("Ferroan west", &all).unwrap_err();
        assert!(error.contains("have gaps"), "{error}");
    }

    /// `Tally` does not implement `Debug`, which `Result::unwrap_err` requires
    /// of the accepted value; this pulls the error out and panics with a
    /// stated message when the tally accepted what the bound should refuse.
    fn refused(result: Result<Tally, String>) -> String {
        match result {
            Ok(_) => panic!("tally accepted a settled position outside the bound"),
            Err(error) => error,
        }
    }

    /// The settled position is bounded against each avatar's own spawn before
    /// the fold: entry 028's measured 26 mm creeps pass on both avatars, a
    /// drift past the bound fails on X, a drift past the bound fails on Y,
    /// and an east block sitting at the west spawn fails too - the bound is
    /// per avatar, not one number shared by both.
    #[test]
    fn the_settled_position_is_bounded_against_each_avatars_own_spawn() {
        use ferroan_protocol::msgs::object_update::{ObjectData, RegionData};
        let west_id = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let east_id = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let record = |id: Uuid, local: u32, x: f32, y: f32| -> Record {
            let mut block = vec![0; 76];
            block[POSITION.start..POSITION.start + 4].copy_from_slice(&x.to_le_bytes());
            block[POSITION.start + 4..POSITION.start + 8].copy_from_slice(&y.to_le_bytes());
            let message = ObjectUpdate {
                region_data: RegionData {
                    region_handle: 7,
                    time_dilation: u16::MAX,
                },
                object_data: vec![ObjectData {
                    id: local,
                    p_code: PCODE_AVATAR,
                    full_id: id,
                    object_data: block,
                    ..ObjectData::default()
                }],
                ..ObjectUpdate::default()
            };
            let mut bytes = Vec::new();
            ferroan_protocol::build_packet(&message, 0, true, false, &[], &mut bytes).unwrap();
            Record {
                kind: Kind::UdpOut,
                time_ms: 0,
                bytes,
            }
        };
        // Entry 028's measured creeps on parcel-hide's border ground: the west
        // avatar at x 63.97354 and the east at x 192.02644, each 26 mm from its
        // own spawn, pass.
        let crept = vec![
            record(west_id, 9, 63.973_54, 128.0),
            record(east_id, 11, 192.026_44, 128.0),
        ];
        tally(&crept, west_id, east_id, "Ferroan").unwrap();
        // A drift past the bound fails on X.
        let drifted = vec![
            record(west_id, 9, 64.06, 128.0),
            record(east_id, 11, 192.0, 128.0),
        ];
        let error = refused(tally(&drifted, west_id, east_id, "Ferroan"));
        assert!(error.contains("settled at X 64.06"), "{error}");
        assert!(error.contains("outside the 0.05 m bound"), "{error}");
        // A drift past the bound fails on Y.
        let drifted = vec![
            record(west_id, 9, 64.0, 128.06),
            record(east_id, 11, 192.0, 128.0),
        ];
        let error = refused(tally(&drifted, west_id, east_id, "Ferroan"));
        assert!(error.contains("settled at Y 128.06"), "{error}");
        // An east block sitting at the west spawn fails: the bound is each
        // avatar's own, not one number shared by both.
        let crossed = vec![
            record(west_id, 9, 64.0, 128.0),
            record(east_id, 11, 64.0, 128.0),
        ];
        let error = refused(tally(&crossed, west_id, east_id, "the C# capture"));
        assert!(
            error.contains("settled at X 64, -128 m from its own 192 spawn"),
            "{error}"
        );
    }
}
