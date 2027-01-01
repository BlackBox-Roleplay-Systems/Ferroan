// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The other avatar's packets from a Ferroan `avatars` run against the C#
//! capture in `fixtures/avatars/avatars.cap`: full `ObjectUpdate`,
//! `AvatarAppearance`, `KillObject` and the minimap's `CoarseLocationUpdate`;
//! and the `UUIDNameReply` packets against `fixtures/avatars/names.cap`.
//! The capture does not record which viewer a datagram went to. Login
//! appearances are tied to the `UseCircuitCode` that opened that login.
//! Other kinds are compared per avatar, and each minimap list by its `You`
//! index. The live run is redacted the way the fixture was before the bytes
//! are compared; the names are checked on the raw run.

use std::io::Read;
use std::path::Path;
use std::thread;
use std::time::Duration;

use ferroan_bot::scenario::UNKNOWN_NAME_ID;
use ferroan_capture::{Kind, Record, redact_records};
use ferroan_protocol::msgs::{
    AvatarAppearance, CoarseLocationUpdate, ImprovedTerseObjectUpdate, KillObject, ObjectUpdate,
    UUIDNameReply, UseCircuitCode,
};
use ferroan_protocol::{IncomingPacket, Msg, PacketFlags, Writer, parse_packet, str_field};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// `PCode.Avatar`.
const PCODE_AVATAR: u8 = 47;
/// `ferroan_capture` file magic. The crate keeps the constant private.
const CAPTURE_MAGIC: &[u8] = b"FERROCAP1";
/// The collision plane and the position inside the 76-byte avatar block.
///
/// The order is the pin's own writer, `LLClientView.cs` 7102-7128: the
/// `HasCollisionPlane` byte, then the 16-byte `Vector4` at 7112, then `//
/// Position` / `position.ToBytes` at 7119-7121. The whole `Vector3` is what a
/// collision plane's distance is measured against, and [`masked_full`] folds
/// both fields: neither is a byte the two engines share.
const PLANE: std::ops::Range<usize> = 0..16;
const POSITION: std::ops::Range<usize> = 16..28;
/// `Vector4.UnitW`, as the stand-in leaves it and as
/// `ScenePresence.PhysicsCollisionUpdate` writes while a character reports no
/// feet contact (`ScenePresence.cs` 5718-5719, 5741-5742).
const UNIT_W: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0x3f];
/// The avatar's velocity inside that 76-byte block: three `f32` after the
/// plane and the position. `CreateAvatarUpdateBlock` writes
/// `data.Velocity.ToBytes` at `LLClientView.cs` 7431 and then clears 12 bytes
/// of acceleration at 7433-7434, so the block's layout is plane, position,
/// velocity, acceleration, rotation, angular velocity.
const FULL_VELOCITY: std::ops::Range<usize> = 28..40;
/// The position and the velocity inside the 60-byte avatar **terse** block: the
/// bytes `CreateAvatartImprovedTerseBlock` (`LLClientView.cs` 7352-7411) writes
/// between its leading datasize byte and its two trailing texture bytes, read
/// the way `crates/ferroan-scene/src/walk_capture.rs` reads them.
const TERSE_POSITION: std::ops::Range<usize> = 22..34;
const TERSE_VELOCITY: std::ops::Range<usize> = 34..40;
/// The pin's zero for a clamped-short word. `Utils.UIntToBytes(0x7fff7fff)` and
/// `Utils.UInt16ToBytes(0x7fff)` write the terse block's acceleration under the
/// comment "Acceleration is zero" (`LLClientView.cs` 7378-7380), so `32767` on
/// all three of the words at [`TERSE_VELOCITY`] is a character not moving. The
/// committed C# capture reads that on the owner throughout and on the walker
/// once the bot's walk ends; a walker mid-stride reads 33251 there.
const ZERO_SHORT: u16 = 0x7fff;
/// `Constants.RegionSize`, the denominator of the pin's coarse scale
/// (`SceneGraph.cs` 240-250). This scenario runs on a 256 m region
/// (`crates/ferroan-scene/src/frame.rs` 1280's `REGION_SIZE`), where the scale
/// is `1.0 / (256.0 / 256.0)` and so exactly 1.0: the multiply moves nothing.
const REGION_SIZE: f32 = 256.0;
/// The region this scenario runs on, in metres. A 256 m region makes the pin's
/// scale exactly 1.0, so the dot is the truncation of the reported position; a
/// larger one would scale first, and [`dot_cell`] scales.
const REGION_METRES: [f32; 2] = [256.0, 256.0];
/// The `avatars` scenario's spawn, in X and Y.
///
/// Both harness accounts arrive at `Vec3::new(128.0, 128.0, 30.0)`
/// (`tools/bot/src/scenario.rs` 1632's `ARRIVE_AT`, and
/// `crates/ferroan-region/src/simulation_client.rs` 2428's `circuit.start_pos`),
/// and the committed C# capture's five full avatar blocks carry X and Y 128.0
/// exactly, as does the fresh C# run [entry 028] measured at the pin.
///
/// [entry 028]: ../../../docs/testing/entries/live-harness/028-three-scenarios-read-the-regime-they-ran-in.md
const SPAWN: [f32; 2] = [128.0, 128.0];
/// How far a settled character may sit from where the scenario put it, on each
/// axis a comparator reads: 50 mm.
///
/// One number, read from three places, because it is one fact about the Jolt
/// character: it is still creeping when the packet that carries its position
/// goes out. [`judge_settle`] reads it on the two horizontal axes against
/// [`SPAWN`]; `login_capture::compare_local_chat` reads it on all three against
/// the arrival the run last recorded for its own speaker;
/// `parcel_hide_capture::judge_settle` reads it on the two horizontal axes
/// against each avatar's own spawn, before the fold that hides the position.
///
/// **26 mm measured** is the first reason. The worst horizontal settle Q924 has
/// measured is 26.5 mm and 26.4 mm, on parcel-hide's border ground, where the
/// Jolt character creeps to x 63.97353744506836 and x 192.0264434814453 against
/// a 64.0 and a 192.0 spawn; on the nearly level home ground the same character
/// settles to within a millimetre of the spawn, on a side that does not repeat
/// from run to run ([entry 028]). **22 mm on Z measured** is the second, and it
/// is the vertical one the chat comparison needs: a chat run kept during this
/// repair round, `.scratch/live/runs/26400-3212363`, recorded its speaker's
/// arrival at (128.0, 128.0, 28.167736) while its `ferroan harness chat` packet
/// carried (127.99999, 127.99999, 28.189846), so Z had crept 22.11 mm between
/// the two while X and Y moved 7.6 micrometres, which is the rounding of
/// 127.99999 against 128.0 and not a creep at all. Of the nine chat runs this
/// host keeps, that one is the only one whose components differ: the other eight
/// carry 0.0 mm on all three, and eight further runs of the scenario passed with
/// the exact comparison still in place, so the rule refused some runs and passed
/// the rest — which is what made it a queue blocker rather than a failure.
/// 50 mm is the worst of the two creeps rounded up with room for a second run,
/// and it is a hundredth of a metre, not a cell: the bound says the character
/// came to rest where the scenario put it, and says nothing about agreeing with
/// C#, which does not creep at all.
pub(super) const SETTLE_BOUND: f32 = 0.05;

/// How close to a cell border the reported coordinate must lie for the dot of
/// the neighbouring cell to be admitted, in metres of the reported position:
/// 10 mm, a hundredth of this scenario's 1 m cell.
///
/// **The dot and the report are not one position.** The pin builds a coarse
/// list on a thread-pool work item reading `sp.AbsolutePosition` live
/// (`Scene.cs` 1796-1812 under `m_sendingCoarseLocations`), while the position
/// a report carries went out from the frame loop, and an avatar that has come
/// to rest still creeps by less than a report's threshold. Both harness
/// accounts spawn exactly on a cell edge - X and Y 128.0 in a 256 m region,
/// where the pin's scale is 1.0 - so a creep of a fraction of a millimetre
/// moves the dot to the next cell while the last report still truncates to the
/// one before it. The merge queue refused a run that way - the report said
/// 128, 128 and the dot was 127, 127, the true position having been a hair
/// below 128 - and [Q973](../../../docs/found/Q973.md) carries the run.
///
/// 10 mm is ten times the creep entry 028 measured on this nearly level home
/// ground - under a millimetre, on a side that does not repeat from run to
/// run - and a hundredth of a cell, so it admits a creep across the border the
/// two cells share and refuses every dot further from it. It is a band on the
/// harness's judgement and not on either server: [`dot_cell`] and the pin's own
/// formula in `crates/ferroan-scene/src/coarse.rs` keep the exact truncation,
/// and Q957 repairs the creep itself.
const CELL_BORDER_BAND: f32 = 0.01;

/// The pin's `MaxSlopeAngle`: the angle above which a contact is not a support.
///
/// The descriptor's `desc_max_slope` `3F5F66F3`, 0.8726646 rad (50 degrees),
/// recorded at [Q199c](../../../docs/found/Q199c.md) 63 and read back by
/// `crates/ferroan-physics/src/native/avatar.rs` 2499 through
/// `JPH_CharacterBase_GetCosMaxSlopeAngle`. Q153d's table judges the slope
/// verdict "exact against `MaxSlopeAngle`", so a comparator needs the number and
/// not a tolerance around it.
const MAX_SLOPE_ANGLE: f32 = f32::from_bits(0x3F5F_66F3);

/// One recorded collision plane: the sixteen bytes an avatar block carried at
/// [`PLANE`], read as the `Vector4` they are.
///
/// This is the shape Q834's comparator judges. It is separate from the block
/// bytes themselves because a recording carries the plane on its own, in a text
/// column, with no block around it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    /// The block's own bytes, kept so a comparison can say two planes differ
    /// without claiming a reason for it.
    raw: [u8; 16],
    /// [`UNIT_W`]: the region computed no plane for this block. Two cases
    /// collapse into it - an empty contact list, and contacts none of them under
    /// the feet - and a falling avatar gets a third shape (`ScenePresence.cs`
    /// 2014-2025), so "none" is a measurement and not an absence of one.
    none: bool,
    /// The normal as the block carries it, which is a unit vector at the pin and
    /// is not renormalised here: the recording's own header says its plane column
    /// is unnormalised, and renormalising would hide a block that is not.
    normal: [f32; 3],
    /// The distance term: the contact point dotted with the normal.
    distance: f32,
}

impl Plane {
    /// Whether the block carried no plane at all.
    pub(crate) fn is_none(&self) -> bool {
        self.none
    }

    /// The block's own bytes.
    pub(crate) fn raw(&self) -> [u8; 16] {
        self.raw
    }

    /// The normal and the distance term, or `None` when the block carried no
    /// plane.
    pub(crate) fn measured(&self) -> Option<([f32; 3], f32)> {
        if self.none {
            None
        } else {
            Some((self.normal, self.distance))
        }
    }

    /// The signed distance from `point` to this plane, `normal · point - distance`.
    ///
    /// For a support under an avatar this is how far the avatar's own point sits
    /// above the surface it is on, which is what Q153d's table calls the depth
    /// against that face. It follows the normal the block carries, so on a ramp it
    /// is a perpendicular distance and not a height.
    pub(crate) fn above(&self, point: [f32; 3]) -> Option<f32> {
        let (normal, distance) = self.measured()?;
        Some(normal[0] * point[0] + normal[1] * point[1] + normal[2] * point[2] - distance)
    }

    /// The angle in degrees between this plane's normal and up.
    pub(crate) fn tilt_degrees(&self) -> Option<f32> {
        let (normal, _) = self.measured()?;
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
            .sqrt()
            .max(f32::EPSILON);
        Some((normal[2] / length).clamp(-1.0, 1.0).acos().to_degrees())
    }

    /// Whether the pin's [`MAX_SLOPE_ANGLE`] calls this plane a support, and so
    /// whether Q153d's table reads it as walkable or unwalkable. That verdict is
    /// exact in the table, so this is a comparison and not a band.
    pub(crate) fn walkable(&self) -> Option<bool> {
        let (normal, _) = self.measured()?;
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
            .sqrt()
            .max(f32::EPSILON);
        Some(normal[2] / length >= MAX_SLOPE_ANGLE.cos())
    }
}

/// This module's second entry point, and the only one that accepts a collision
/// plane: the sixteen bytes one recorded avatar block carried at [`PLANE`],
/// decoded into the normal and the distance term that `Vector4` holds.
///
/// Q830's course is one caller: its watching circuit writes the bytes the
/// region actually sent into one column of one file per side, the run passes on
/// one metre of travel whatever the geometry did, and Q834 judges those planes.
/// Reading them through here keeps the layout, the [`UNIT_W`] sentinel and the
/// slope verdict in the one place that already owns them, instead of a second
/// copy beside the comparator.
///
/// This doc used to say the other caller's fixture held avatars that never
/// touched anything, so that a plane there was a bug. It does not. Q924 read
/// `fixtures/avatars/avatars.cap` sixteen bytes at a time and it carries two
/// measured planes, one per avatar: the second bot's `(-0, -0, 1, 26.300724)` at
/// position Z 28.1318245 and the owner's `(0.00999922864, 0.00999922864,
/// 0.999899983, 27.5573025)` at Z 26.016367. A fresh C# run at the pin under the
/// shipped selection - no `--physics` flag, so `physics = ubODE` at
/// `RegionServerDefaults.ini` 313 - sends the same two bytes for bytes, the local
/// ids apart. [`compare_avatars`] refuses a measured plane under
/// [`Physics::Basic`](crate::live_args::Physics::Basic) alone, which is all the
/// fixture's silence about one ever supported.
///
/// Every component is checked before it is returned: a block whose plane column
/// decodes to a NaN or an infinity is refused by name rather than carried into a
/// comparison, because an angle or a depth computed from it would be a number
/// with no witness.
pub(crate) fn recorded_plane(raw: [u8; 16]) -> Result<Plane, String> {
    let word = |at: usize| -> Result<f32, String> {
        let mut buffer = [0_u8; 4];
        buffer.copy_from_slice(
            raw.get(at..at + 4)
                .ok_or("a plane column is not 16 bytes")?,
        );
        let value = f32::from_le_bytes(buffer);
        if value.is_finite() {
            Ok(value)
        } else {
            Err(format!(
                "an avatar collision plane carries a non-finite component at byte {at}"
            ))
        }
    };
    let normal = [word(0)?, word(4)?, word(8)?];
    let distance = word(12)?;
    Ok(Plane {
        none: raw == UNIT_W,
        raw,
        normal,
        distance,
    })
}

/// The little-endian `f32` an avatar block carries at `from`, or `None` when the
/// block is too short to hold one. A block is checked for its length before this
/// is called, so `None` here means a block the wire did not carry whole.
fn block_float(object_data: &[u8], from: usize) -> Option<f32> {
    object_data
        .get(from..from + 4)
        .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        .map(f32::from_le_bytes)
}

/// One avatar block's collision plane judged against the pin's rule for a run
/// whose physics selection is `physics`. `Ok(true)` is a measured plane,
/// `Ok(false)` the pin's own [`UNIT_W`].
///
/// The rule is `ScenePresence.PhysicsCollisionUpdate` (`ScenePresence.cs`
/// 5705-5743). It sends [`UNIT_W`] while the character reports no contact
/// (5718-5719) and while its contacts carry no `CharacterFeet` one (5741-5742),
/// and otherwise the lowest feet contact's own surface: the contact's
/// `SurfaceNormal` negated, and the contact's position dotted with that negated
/// normal (5726-5739). So a measured plane is a support under the avatar it
/// travels with, and three things follow from the negation and are checked
/// here, each of them a sign or a comparison and not a band:
///
/// * the pin's [`MAX_SLOPE_ANGLE`] admits the normal ([`Plane::walkable`]),
///   which also puts it pointing up - a contact whose negated normal faces
///   down is not a support;
/// * the avatar's own position at [`POSITION`] sits on the plane's positive
///   side ([`Plane::above`]), so the distance term is a projection of a point
///   below the avatar and not of one above it;
/// * every component is finite, which [`recorded_plane`] refuses by name
///   before either is reached.
///
/// The selection decides which of the two shapes is a bug. Under
/// [`Physics::Basic`](crate::live_args::Physics::Basic) the actor is
/// `BasicPhysicsActor`, whose `IsColliding` and `Velocity` are auto-properties
/// nothing writes during a flight (`BasicPhysicsActor.cs` 90, 170), so the
/// contact list stays empty and the block keeps `ScenePresence.cs` 311's field
/// initialiser: a measured plane there is the bug this row used to refuse
/// outright. Under a selection that resolves to a character engine - the
/// shipped one since Q924, whose `physics = ubODE`
/// (`RegionServerDefaults.ini` 313) is among `COLLISION_ENGINES` - a measured
/// plane is the answer, and a run that carries none has not run an engine.
///
/// What the two engines' planes *read* is not comparable and is not claimed:
/// the shipped C# region reads ubODE and Ferroan reads Jolt, and a contact
/// point and a normal estimate differ in their low digits between them. Q924
/// measured both against this fixture - the owner's `0.00999922864,
/// 0.00999922864` against Ferroan's `-0.00973794889, 0.0100527592`, each about
/// a hundredth of a radian off vertical with the opposite X - which is why
/// [`masked_full`] folds the plane and [`compare_avatars`] names the difference
/// instead of asserting a byte.
///
/// [`parcel_hide_capture::compare`](super::parcel_hide_capture::compare) judges
/// the same two shapes over the same two engines for the same reason, and its
/// runs carry a measured plane on one avatar block apiece, so the rule lives
/// here once.
pub(super) fn judged_plane(
    object_data: &[u8],
    physics: crate::live_args::Physics,
) -> Result<bool, String> {
    let raw: [u8; 16] = object_data
        .get(PLANE)
        .and_then(|plane| <[u8; 16]>::try_from(plane).ok())
        .ok_or("an avatar block carries no collision plane at its own offset")?;
    let plane = recorded_plane(raw)?;
    if physics.is_basic() {
        return if plane.is_none() {
            Ok(false)
        } else {
            Err(
                "an avatar ObjectUpdate carries a collision plane under BasicPhysics, whose \
                 actor is never told of a contact"
                    .into(),
            )
        };
    }
    let Some((normal, _)) = plane.measured() else {
        return Ok(false);
    };
    if plane.walkable() != Some(true) {
        return Err(format!(
            "an avatar ObjectUpdate carries a collision plane whose normal ({}, {}, {}) the \
             pin's MaxSlopeAngle does not admit as a support",
            normal[0], normal[1], normal[2]
        ));
    }
    let missing = "an avatar block carries no position at its own offset";
    let float_at = |from: usize| block_float(object_data, from).ok_or(missing);
    let position = [
        float_at(POSITION.start)?,
        float_at(POSITION.start + 4)?,
        float_at(POSITION.start + 8)?,
    ];
    let depth = plane
        .above(position)
        .ok_or("a measured collision plane has no normal to measure against")?;
    if depth <= 0.0 {
        return Err(format!(
            "an avatar ObjectUpdate carries a collision plane whose support is {} from the \
             avatar's own position, so it is not under the avatar",
            depth
        ));
    }
    Ok(true)
}

/// One avatar packet and its header flags.
struct Seen<T> {
    flags: u8,
    message: T,
}

#[derive(Default)]
struct AvatarPackets {
    fulls: Vec<Seen<ObjectUpdate>>,
    appearances: Vec<Seen<AvatarAppearance>>,
    kills: Vec<Seen<KillObject>>,
    names: Vec<Seen<UUIDNameReply>>,
    /// `flags` here is the whole first header byte, and the extra-header
    /// length must be 0: C# writes this header by hand.
    coarse: Vec<Seen<CoarseLocationUpdate>>,
}

fn outgoing(records: &[Record]) -> Vec<IncomingPacket> {
    records
        .iter()
        .filter(|record| record.kind == Kind::UdpOut)
        .filter_map(|record| parse_packet(&record.bytes).ok())
        // A resend repeats a datagram already counted.
        .filter(|packet| packet.flags & PacketFlags::RESENT == 0)
        .collect()
}

fn avatar_packets(records: &[Record], agents: &[Uuid]) -> Result<AvatarPackets, String> {
    let mut found = AvatarPackets::default();
    for packet in outgoing(records) {
        if packet.id == ObjectUpdate::ID {
            let message = packet
                .decode::<ObjectUpdate>()
                .map_err(|_| "an ObjectUpdate did not decode".to_string())?;
            if message.object_data.len() == 1
                && message.object_data[0].p_code == PCODE_AVATAR
                && agents.contains(&message.object_data[0].full_id)
            {
                found.fulls.push(Seen {
                    flags: packet.flags,
                    message,
                });
            }
        } else if packet.id == AvatarAppearance::ID {
            let message = packet
                .decode::<AvatarAppearance>()
                .map_err(|_| "an AvatarAppearance did not decode".to_string())?;
            if agents.contains(&message.sender.id) {
                found.appearances.push(Seen {
                    flags: packet.flags,
                    message,
                });
            }
        } else if packet.id == CoarseLocationUpdate::ID {
            let message = packet
                .decode::<CoarseLocationUpdate>()
                .map_err(|_| "a CoarseLocationUpdate did not decode".to_string())?;
            found.coarse.push(Seen {
                flags: packet.flags,
                message,
            });
        } else if packet.id == KillObject::ID {
            let message = packet
                .decode::<KillObject>()
                .map_err(|_| "a KillObject did not decode".to_string())?;
            found.kills.push(Seen {
                flags: packet.flags,
                message,
            });
        } else if packet.id == UUIDNameReply::ID {
            let message = packet
                .decode::<UUIDNameReply>()
                .map_err(|_| "a UUIDNameReply did not decode".to_string())?;
            found.names.push(Seen {
                flags: packet.flags,
                message,
            });
        }
    }
    Ok(found)
}

/// The first header byte and the extra-header length of every outgoing
/// `CoarseLocationUpdate`, resends included (there should be none).
fn coarse_headers(records: &[Record]) -> Vec<(u8, u8)> {
    records
        .iter()
        .filter(|record| record.kind == Kind::UdpOut)
        .filter(|record| {
            parse_packet(&record.bytes).is_ok_and(|packet| packet.id == CoarseLocationUpdate::ID)
        })
        .filter_map(|record| Some((*record.bytes.first()?, *record.bytes.get(5)?)))
        .collect()
}

/// The C# and Ferroan minimap headers, from [`coarse_headers`].
type Headers<'a> = (&'a [(u8, u8)], &'a [(u8, u8)]);

/// A minimap list with the location bytes zeroed: the agents, `You` and
/// `Prey` are what must match byte for byte.
fn masked_coarse(update: &CoarseLocationUpdate) -> Vec<u8> {
    let mut update = update.clone();
    for location in &mut update.location {
        *location = Default::default();
    }
    body(&update)
}

/// One position a server reported for an avatar, and whether the packet's own
/// velocity said the character was not moving.
///
/// Two packet kinds carry an avatar's position, and reading only the first
/// makes the minimap rule look impossible. The full `ObjectUpdate` block
/// arrives at login and on a movement the server calls significant: the
/// committed C# capture carries five of them. The `ImprovedTerseObjectUpdate`
/// block is what the frame loop sends every frame the avatar sits in a viewer's
/// interest list, and it carries the walker's whole four metres: the same
/// capture carries 32. Every one of those five full blocks says X and Y 128.0
/// exactly while the dots on the lists after them say 127 and 131.
#[derive(Clone)]
struct Report {
    /// The agent uuid, from the full block's `FullID`. `scrub_datagram` leaves
    /// that field alone - the name carries none of Agent, User, Owner, Creator,
    /// Abuser or Reporter (`docs/CAPTURES.md` 80) - so even a redacted capture
    /// still names its avatars here, while its `CoarseLocationUpdate`
    /// `AgentID` fields are all the placeholder. `None` while only terse blocks
    /// have been read: those name the local id alone (`LLClientView.cs`
    /// 7354-7358).
    agent: Option<Uuid>,
    local_id: u32,
    /// `OffsetPosition`, the value `AbsolutePosition` returns while the avatar
    /// has a physics actor and is not seated (`ScenePresence.cs` 783-790 and
    /// 856-858) - and the value `GetCoarseLocations` scales and
    /// `SendCoarseLocationUpdate` truncates (`SceneGraph.cs` 253-262,
    /// `LLClientView.cs` 4865-4867).
    position: [f32; 3],
    /// Whether the packet's own velocity said the character was not moving.
    at_rest: bool,
}

/// The latest position each harness avatar reported in one capture, in the
/// order the avatars first reported, judged against the lists that follow.
#[derive(Default, Debug)]
struct Rows {
    /// `CoarseLocationUpdate` packets the capture sent.
    lists: usize,
    /// Lists sent before the first avatar reported, when there is nothing to
    /// compare a dot with.
    before_arrival: usize,
    /// Lists skipped because an avatar had not come to rest in the report
    /// before it.
    moving: usize,
    /// Dots compared against their own avatar's last reported position.
    judged: usize,
    /// Of those, the dots [`judge_dot`] admitted through the [`CELL_BORDER_BAND`]
    /// at a cell border rather than by exact agreement. Zero on the C# capture,
    /// whose dots are every one of them the truncation of the position its own
    /// avatar reported; a count above zero on a live run names a creep across a
    /// border instead of hiding it.
    banded: usize,
    /// Dots whose list named no harness avatar and whose order matched no
    /// report.
    unmatched: usize,
    /// Dots whose list named no real agent id, because the scrub had replaced
    /// every `AgentID` with the placeholder, so the dot was matched by the
    /// list's own order and not by agent id.
    by_order: usize,
    /// The last dot of the last judged list carrying both avatars: the walk
    /// witness, and the one dot the settle bound cannot reach.
    last_pair: Option<[u8; 3]>,
}

/// C#'s unchecked `(byte)` of a float on .NET 10: NaN is 0, anything else
/// truncates toward zero to an `int` and keeps its low eight bits.
///
/// This mirrors `ferroan_scene`'s `coarse::csharp_byte`, which carries the
/// .NET-10 witness, for the reason given at [`dot_cell`].
fn csharp_byte(value: f32) -> u8 {
    if value.is_nan() {
        return 0;
    }
    (value as i32) as u8
}

/// The X and Y cell the pin's formula puts a dot at, from the position the
/// avatar's own last report carried.
///
/// `GetCoarseLocations` multiplies X and Y by `1.0 / (RegionSize / 256.0)` and
/// `SendCoarseLocationUpdate` writes `(byte)` of each (`SceneGraph.cs`
/// 240-262, `LLClientView.cs` 4865-4867). At this scenario's 256 m region the
/// scale is exactly 1.0, so what is compared is the truncation of the reported
/// position and nothing else.
///
/// The formula is re-derived from the pin rather than called through
/// `ferroan_scene::coarse`: `csharp_byte` and `gather` there are the product's
/// own port, and a comparator that computed its expected value through them
/// would agree with the product by construction and witness nothing.
fn dot_cell(position: [f32; 3], region_metres: [f32; 2]) -> [u8; 2] {
    let scale = |size: f32| {
        let ratio = size / REGION_SIZE;
        if ratio == 0.0 { 1.0 } else { 1.0 / ratio }
    };
    [
        csharp_byte(position[0] * scale(region_metres[0])),
        csharp_byte(position[1] * scale(region_metres[1])),
    ]
}

/// The three `f32` a block carries at `range`, or `None` when it is too short to
/// hold them. Every block is checked for its length before this is called, so
/// `None` means a block the wire did not carry whole.
fn block_triple(object_data: &[u8], range: std::ops::Range<usize>) -> Option<[f32; 3]> {
    let (x, y, z) = (
        block_float(object_data, range.start)?,
        block_float(object_data, range.start + 4)?,
        block_float(object_data, range.start + 8)?,
    );
    Some([x, y, z])
}

/// The three clamped shorts a terse block carries at `range`, or `None` when it
/// is too short to hold them.
fn block_shorts(object_data: &[u8], range: std::ops::Range<usize>) -> Option<[u16; 3]> {
    let words: Vec<u16> = range
        .step_by(2)
        .filter_map(|from| {
            object_data
                .get(from..from + 2)
                .and_then(|bytes| <[u8; 2]>::try_from(bytes).ok())
                .map(u16::from_le_bytes)
        })
        .collect();
    words.try_into().ok()
}

/// The report a full `ObjectUpdate`'s avatar block carries, or `None` when the
/// packet is not one - not a single block, not `PCode.Avatar`, not the 76 bytes
/// [`masked_full`] reads - or when it names an avatar outside `agents`.
///
/// The rest state is the block's own `Velocity` (`LLClientView.cs` 7431), three
/// `f32` that are zero when the character is not moving.
fn full_avatar(packet: &IncomingPacket, agents: &[Uuid]) -> Result<Option<Report>, String> {
    let message = packet
        .decode::<ObjectUpdate>()
        .map_err(|_| "an ObjectUpdate did not decode".to_string())?;
    let Some(block) = message.object_data.first() else {
        return Ok(None);
    };
    if message.object_data.len() != 1
        || block.p_code != PCODE_AVATAR
        || block.object_data.len() != 76
        || !agents.contains(&block.full_id)
    {
        return Ok(None);
    }
    let Some(position) = block_triple(&block.object_data, POSITION) else {
        return Ok(None);
    };
    let Some(velocity) = block_triple(&block.object_data, FULL_VELOCITY) else {
        return Ok(None);
    };
    Ok(Some(Report {
        agent: Some(block.full_id),
        local_id: block.id,
        position,
        at_rest: velocity.iter().all(|component| *component == 0.0),
    }))
}

/// The report of every avatar block in one `ImprovedTerseObjectUpdate`, each
/// carrying no agent uuid: a terse block names its local id and nothing else.
/// A terse update carries the avatar's and any prim's blocks together, and
/// `data[5]` is the kind byte - 1 is an avatar (`LLClientView.cs` 7360 writes
/// the 1), 0 a prim - so the prims are skipped rather than read as avatars.
///
/// The rest state is the block's velocity at [`TERSE_VELOCITY`], three clamped
/// shorts that all read [`ZERO_SHORT`] when the character is not moving.
fn terse_avatars(packet: &IncomingPacket) -> Result<Vec<Report>, String> {
    let message = packet
        .decode::<ImprovedTerseObjectUpdate>()
        .map_err(|_| "an ImprovedTerseObjectUpdate did not decode".to_string())?;
    let mut found = Vec::new();
    for block in &message.object_data {
        if block.data.len() != ferroan_scene::terse::AVATAR_TERSE_LEN
            || block.data.get(5) != Some(&1)
        {
            continue;
        }
        let Some(local_id) = block
            .data
            .get(0..4)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            .map(u32::from_le_bytes)
        else {
            continue;
        };
        let Some(position) = block_triple(&block.data, TERSE_POSITION) else {
            continue;
        };
        let Some(velocity) = block_shorts(&block.data, TERSE_VELOCITY) else {
            continue;
        };
        found.push(Report {
            agent: None,
            local_id,
            position,
            at_rest: velocity.iter().all(|word| *word == ZERO_SHORT),
        });
    }
    Ok(found)
}

/// Records one position report, replacing the latest one for that local id and
/// keeping an agent uuid a full block had already named.
fn record_report(found: &mut Vec<Report>, report: &Report) {
    match found
        .iter_mut()
        .find(|seen| seen.local_id == report.local_id)
    {
        Some(seen) => {
            seen.agent = seen.agent.or(report.agent);
            seen.position = report.position;
            seen.at_rest = report.at_rest;
        }
        None => found.push(report.clone()),
    }
}

/// One dot of one list against its own avatar's last report.
///
/// The message carries both values: the cell the wire sent and the cell the
/// reported position truncates to.
///
/// **The two are not one position, and the dot is not required to equal the
/// truncation exactly.** An avatar that has come to rest still creeps by less
/// than a report's threshold, so the cell the pin's work item computed the dot
/// from can lie on the other side of a border the last report has not crossed.
/// The neighbouring cell is therefore admitted on an axis whose reported
/// coordinate lies within [`CELL_BORDER_BAND`] of the border the two cells
/// share, **each axis on its own**: an axis that agrees exactly, or that sits
/// within the band of its own border, costs nothing to the other. Every other
/// difference is an error, and the error names the axis, the distance from the
/// border and the band.
///
/// **A coordinate that is not a finite number gets no allowance.** Every
/// coordinate this comparison reads is checked before any of them is compared,
/// Z included. A NaN maps to cell 0 through [`csharp_byte`] and the band's
/// distance reads false of it rather than outside it, so a dot one cell from
/// that 0 was admitted through a band it never earned; an infinity names no cell
/// of its own, and a dot agreeing with what its byte conversion produced was
/// accepted as an exact agreement. The error names the avatar, the axis and the
/// value.
///
/// Returns `Ok(true)` when the dot equalled the truncation and `Ok(false)` when
/// the band admitted it, so the report line says which of the two happened and
/// a run that needed the band does not look like a run that did not.
fn judge_dot(side: &str, agent: Uuid, dot: [u8; 3], report: &Report) -> Result<bool, String> {
    for (axis, value) in [
        ("X", report.position[0]),
        ("Y", report.position[1]),
        ("Z", report.position[2]),
    ] {
        if value.is_finite() {
            continue;
        }
        return Err(format!(
            "{side}'s minimap dot for {} was not judged: that avatar's own last \
             reported position ({}, {}, {}) carries {axis} {value}, which is not a \
             finite number. The pin scales a position and truncates it to a byte \
             (SceneGraph.cs 253-262, LLClientView.cs 4865-4867), and a reading that \
             is not a number has no cell of its own to truncate to: the byte \
             conversion maps a NaN to 0, and the band's distance from the border \
             reads false of a NaN rather than outside it, so a dot one cell from \
             that 0 would be admitted by the {CELL_BORDER_BAND} m band at a cell \
             border. A coordinate that is not a number is not a position a dot can \
             be judged against, so the walk fails here and names it",
            agent.simple(),
            report.position[0],
            report.position[1],
            report.position[2]
        ));
    }
    let expected = dot_cell(report.position, REGION_METRES);
    if [dot[0], dot[1]] == expected {
        return Ok(true);
    }
    for axis in 0..2 {
        let (got, want) = (dot[axis], expected[axis]);
        if got == want {
            continue;
        }
        let away = got.abs_diff(want);
        // The border the two cells share, in metres of the reported position:
        // the upper cell's lower edge, scaled back out of the pin's cell index.
        // On this scenario's 256 m region the scale is 1.0 and the border is the
        // whole number itself.
        let border = f32::from(got.max(want)) * REGION_METRES[axis] / REGION_SIZE;
        let off = (report.position[axis] - border).abs();
        if away != 1 || off > CELL_BORDER_BAND {
            let cells = if away == 1 {
                "one cell".to_string()
            } else {
                format!("{away} cells")
            };
            return Err(format!(
                "{side}'s minimap dot for {} is at cell ({}, {}), but that avatar's own last \
                 reported position ({}, {}, {}) truncates to ({}, {}) under the pin's formula \
                 (SceneGraph.cs 253-262, LLClientView.cs 4865-4867), and the avatar had come to \
                 rest before the list: on {} the dot is {cells} from the cell that position \
                 truncates to, and the reported {} {} lies {off} m from the border those two \
                 cells share, outside the {CELL_BORDER_BAND} m band a resting avatar's creep can \
                 cross - the dot and the report are two readings of a position still settling, \
                 and only that band stands between them",
                agent.simple(),
                dot[0],
                dot[1],
                report.position[0],
                report.position[1],
                report.position[2],
                expected[0],
                expected[1],
                ["X", "Y"][axis],
                ["X", "Y"][axis],
                report.position[axis]
            ));
        }
    }
    Ok(false)
}

/// One full avatar block's X and Y against the spawn: the bound on the position
/// [`masked_full`] folds beside the collision plane. Outside it the check fails.
fn judge_settle(side: &str, object_data: &[u8]) -> Result<(), String> {
    let Some(position) = block_triple(object_data, POSITION) else {
        return Ok(());
    };
    for (axis, value, spawn) in [("X", position[0], SPAWN[0]), ("Y", position[1], SPAWN[1])] {
        let drift = value - spawn;
        if drift.abs() > SETTLE_BOUND {
            return Err(format!(
                "{side}'s avatar settled at {axis} {value}, {drift:+} m from the {spawn} \
                 spawn: outside the {SETTLE_BOUND} m bound on each axis, whose reason is \
                 the 26 mm the worst measured settle crept (entry 028)",
            ));
        }
    }
    Ok(())
}

/// The walk witness: the last judged list carrying both avatars must put the
/// walker at least two cells east of the spawn. Without it a run in which the
/// bot never walked would pass [`judge_minimap`] on the strength of two dots
/// agreeing with two positions that never moved.
fn judge_walk(side: &str, rows: &Rows) -> Result<(), String> {
    let last = rows.last_pair.ok_or(format!(
        "{side} sent no judged minimap list carrying both avatars"
    ))?;
    let spawn = SPAWN[0] as u8;
    if last[0] < spawn + 2 {
        return Err(format!(
            "{side}'s last judged minimap list with both avatars has the walker at cell {}, \
             not two cells east of {spawn}",
            last[0]
        ));
    }
    Ok(())
}

/// One capture's judged rows as a clause of the report line. The counts are the
/// witness that the rule was not vacuous: a run where every list was skipped
/// while an avatar was moving, or where every dot was matched by order, says so
/// here rather than passing quietly.
fn rows_clause(side: &str, rows: &Rows) -> String {
    format!(
        "{side}: {} CoarseLocationUpdate, {} dot(s) compared against their own \
         avatar's last reported position, {} of them admitted by the {} m band at a cell \
         border rather than by exact agreement, {} list(s) skipped while an avatar had not \
         come to rest, {} dot(s) matched by the list's own order because the scrub had \
         replaced their AgentID field, {} list(s) sent before the first arrival, {} dot(s) \
         unmatched, the walker's last judged cell {}",
        rows.lists,
        rows.judged,
        rows.banded,
        CELL_BORDER_BAND,
        rows.moving,
        rows.by_order,
        rows.before_arrival,
        rows.unmatched,
        rows.last_pair
            .map_or_else(|| "none".to_string(), |cell| cell[0].to_string())
    )
}

/// One capture's minimap rows judged against that capture's own position
/// reports, in a single pass: the state a list is judged against is the state
/// the stream had reached by the time the list was sent, not the state at the
/// end of the capture.
///
/// A dot can lawfully be sent between two position updates while the avatar is
/// still settling. The pin builds the coarse list on a thread-pool work item
/// (`Scene.cs` 1796-1812, `WorkManager.RunInThreadPool` under
/// `m_sendingCoarseLocations`) reading `sp.AbsolutePosition`, which pulls
/// `PhysicsActor.Position` live (`ScenePresence.cs` 783-790), while the viewer's
/// own position reports go out from the frame loop. So while a character is
/// moving the dot can be ahead of the last report this comparator can see.
///
/// **How the check knows that has ended:** the packet itself witnesses it. The
/// terse block carries the character's velocity as three clamped shorts, and
/// the pin writes `0x7fff` for a zero there - `Utils.UIntToBytes(0x7fff7fff)`
/// and `Utils.UInt16ToBytes(0x7fff)` under the comment "Acceleration is zero"
/// (`LLClientView.cs` 7378-7380). A list is judged only when every avatar that
/// has reported reads [`ZERO_SHORT`] on all three of the velocity words in its
/// last report before the list; while any of them is moving the list is skipped
/// and counted, so a skipped list is visible in the result line rather than a
/// quiet gap. At rest the physics actor is not moving, and it is not held
/// still either: it creeps by less than a report's threshold, so
/// `AbsolutePosition` and the last reported `OffsetPosition` are two readings of
/// one position a fraction of a millimetre apart, and either can sit on the far
/// side of a cell border the spawn lies exactly on. The dot must therefore equal
/// its truncation, or sit in the cell beside it on an axis whose reported
/// coordinate lies within [`CELL_BORDER_BAND`] of the border the two share.
///
/// **A coordinate that is not a finite number is neither.** [`judge_dot`] reads
/// every coordinate of the report before it compares any of them, and refuses a
/// report carrying one on any axis - Z included, which reaches no cell and no
/// border - naming the avatar, the axis and the value. The band admits a creep
/// across a border and nothing else, and a reading that is not a number has no
/// cell of its own for a dot to sit in.
///
/// A dot is matched to its avatar by the agent id its list names. Where the
/// scrub replaced a list's `AgentID` fields with the placeholder - the committed
/// C# fixture - the list's own order stands in for the name, and the list is
/// counted: the pin builds that order from the scene's presence list
/// (`SceneGraph.cs` 253-266 over `GetScenePresences` 963-977, rebuilt on every
/// arrival and removal at 745 and 780), which holds the avatars in the order
/// they arrived. A terse block names a local id and no uuid, so an avatar whose
/// full block a capture never carried is not matched at all.
fn judge_minimap(records: &[Record], side: &str, agents: &[Uuid]) -> Result<Rows, String> {
    let mut found: Vec<Report> = Vec::new();
    let mut rows = Rows::default();
    for packet in outgoing(records) {
        if packet.id == ObjectUpdate::ID {
            if let Some(report) = full_avatar(&packet, agents)? {
                record_report(&mut found, &report);
            }
            continue;
        }
        if packet.id == ImprovedTerseObjectUpdate::ID {
            // A terse block names a local id and no uuid, so the harness
            // membership was decided on the full block that carried it. An
            // avatar whose full block a capture never sent is not matched.
            for report in terse_avatars(&packet)? {
                if found.iter().any(|seen| seen.local_id == report.local_id) {
                    record_report(&mut found, &report);
                }
            }
            continue;
        }
        if packet.id != CoarseLocationUpdate::ID {
            continue;
        }
        let message = packet
            .decode::<CoarseLocationUpdate>()
            .map_err(|_| "a CoarseLocationUpdate did not decode".to_string())?;
        rows.lists += 1;
        if found.is_empty() {
            rows.before_arrival += 1;
            continue;
        }
        if !found.iter().all(|report| report.at_rest) {
            rows.moving += 1;
            continue;
        }
        let last = message.location.len() == 2;
        for (index, dot) in message.location.iter().enumerate() {
            let named = message
                .agent_data
                .get(index)
                .map(|data| data.agent_id)
                .filter(|agent| agents.contains(agent));
            let report = match named {
                Some(agent) => Some(
                    found
                        .iter()
                        .find(|report| report.agent == Some(agent))
                        .ok_or(format!(
                            "{side} sent a minimap dot for {agent} that had reported no position"
                        ))?,
                ),
                None => {
                    rows.by_order += 1;
                    found.get(index)
                }
            };
            let Some(report) = report else {
                rows.unmatched += 1;
                continue;
            };
            let cell = [dot.x, dot.y, dot.z];
            let agent = report
                .agent
                .ok_or(format!("{side} sent a minimap dot no full block named"))?;
            let exact = judge_dot(side, agent, cell, report)?;
            rows.judged += 1;
            if !exact {
                rows.banded += 1;
            }
            if last {
                rows.last_pair = Some(cell);
            }
        }
    }
    Ok(rows)
}

/// Ferroan's minimap lists against C#'s: which agents each list names, in what
/// order, under what header, and in what kinds. Each run sends one list to each
/// viewer every 50 frames, so the count follows the clock and is not compared;
/// the kinds of list are: both avatars to each viewer, and the owner alone
/// after the second bot leaves. A list to a viewer whose avatar has not arrived
/// yet (`You` -1: the owner alone to the second bot, when a 50-frame boundary
/// falls between its UseCircuitCode and its arrival, or an empty list when
/// nobody is root) is allowed on either side. Redaction puts the agent
/// placeholder in every `AgentID`, so the redacted lists are compared with the
/// fixture, and the order (the owner first, as it arrived first) is checked on
/// the raw run.
///
/// The **dots** are not compared here, and are not compared between the two
/// servers. [`judge_minimap`] judges each capture's own dots against that
/// capture's own position reports, by the pin's truncation and the
/// [`CELL_BORDER_BAND`] at a cell border and nothing wider: the two read a
/// different physics module's lowest CharacterFeet contact, so their characters
/// settle to different millimetres and their dots to different cells, and what
/// both must obey is the pin's truncation of the position each of them itself
/// reported. The band is the harness's tolerance for a resting avatar's creep
/// across a border, not a licence to disagree: the C# capture's dots are every
/// one of them the exact truncation, and the run's own line counts how many
/// needed the band.
fn compare_coarse(
    csharp: &[Seen<CoarseLocationUpdate>],
    ferroan: &[Seen<CoarseLocationUpdate>],
    raw: &[Seen<CoarseLocationUpdate>],
    headers: Headers<'_>,
    owner: Uuid,
    chat: Uuid,
) -> Result<String, String> {
    for seen in raw {
        let agents: Vec<Uuid> = seen
            .message
            .agent_data
            .iter()
            .map(|data| data.agent_id)
            .collect();
        if !(agents.is_empty() || agents == [owner] || agents == [owner, chat]) {
            return Err(
                "a Ferroan minimap list does not name the owner, then the second bot".into(),
            );
        }
    }
    if headers
        .0
        .iter()
        .chain(headers.1)
        .any(|header| *header != (0, 0))
    {
        return Err("a CoarseLocationUpdate is not unreliable, unencoded and plain".into());
    }
    // A list to a viewer that is not root yet (`You` -1) depends on whether
    // a 50-frame boundary falls between its UseCircuitCode and its arrival.
    let kinds = |seen: &[Seen<CoarseLocationUpdate>]| {
        let mut kinds: Vec<Vec<u8>> = seen
            .iter()
            .filter(|seen| !seen.message.agent_data.is_empty() && seen.message.index.you != -1)
            .map(|seen| masked_coarse(&seen.message))
            .collect();
        kinds.sort();
        kinds.dedup();
        kinds
    };
    let expected = kinds(csharp);
    if expected.len() != 3 {
        return Err(format!(
            "the C# capture has {} kinds of minimap list; both avatars to each viewer and the owner alone make 3",
            expected.len()
        ));
    }
    if kinds(ferroan) != expected {
        return Err(
            "Ferroan's minimap lists differ from the C# capture in their agents, You or Prey"
                .into(),
        );
    }
    Ok(format!(
        "minimap bytes: {} CoarseLocationUpdate, unreliable and unencoded, carry the agents, You and Prey of the C# capture in the same three kinds; known differences: the number of lists (one every 50 frames) and, past the agents and the two indices, every dot - which judge_minimap judges against each side's own reported position rather than against the other server, the two engines' characters settling to different millimetres",
        ferroan.len()
    ))
}

fn body<M: Msg>(message: &M) -> Vec<u8> {
    let mut writer = Writer::new();
    message.encode_body(&mut writer);
    writer.buf
}

/// `docs/LIMITS.md` `capture.file-bytes`.
const CAPTURE_LIMIT: u64 = 64 * 1024 * 1024;

fn read_limited(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!("could not read {}: {error}", path.display()));
        }
    };
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!(
            "{} exceeds {} ({limit} bytes)",
            path.display(),
            ferroan_diag::CAPTURE_FILE_BYTES
        ));
    }
    Ok(Some(bytes))
}

fn read_capture_file(path: &Path) -> Result<Option<Vec<u8>>, String> {
    read_limited(path, CAPTURE_LIMIT)
}

/// Wait until the estate owner's `AvatarAppearance` is on disk. The caller
/// starts the relog after this. The association with that login is the
/// `UseCircuitCode` that opened it, not a byte offset.
pub(crate) fn wait_for_owner_appearance(path: &Path, owner: Uuid) -> Result<(), String> {
    let started = std::time::Instant::now();
    loop {
        if let Some(bytes) = read_capture_file(path)? {
            let found = owner_appearances(&bytes, owner)?;
            if found.is_some_and(|messages| !messages.is_empty()) {
                return Ok(());
            }
        }
        if started.elapsed() > Duration::from_secs(8) {
            return Err(
                "the first login wrote no AvatarAppearance for the estate owner".to_string(),
            );
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Digest of the estate owner's first `AvatarAppearance`.
pub(crate) fn login_appearance_line(path: &Path, owner: Uuid) -> Result<String, String> {
    let bytes =
        read_capture_file(path)?.ok_or_else(|| format!("could not read {}", path.display()))?;
    let records =
        ferroan_capture::read_complete_prefix(&bytes).map_err(|error| error.to_string())?;
    let all = owner_from_records(&records, owner)?;
    if all.is_empty() {
        return Err("the region sent no AvatarAppearance for the estate owner".to_string());
    }
    Ok(format!(
        "appearance: {} AvatarAppearance for {owner} {}",
        all.len(),
        appearance_digest(&all[0])
    ))
}

/// The C# login's recorded `AvatarAppearance` body.
pub(crate) fn read_recorded_body(path: &Path) -> Result<Vec<u8>, String> {
    match read_limited(path, CAPTURE_LIMIT) {
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) => Err(
            "missing the C# login appearance body; run cargo xtask live run login grid first"
                .to_string(),
        ),
        Err(error) => Err(error),
    }
}

/// Raw `AvatarAppearance` bodies, one per login circuit opened by the owner.
///
/// A non-resent `UseCircuitCode` whose agent id is the owner opens the next
/// login. A non-resent `AvatarAppearance` for the owner belongs to the circuit
/// that is open, and its visual parameters have to be `stored`. The body is
/// the zero-decoded bytes after the message number. Every body on a circuit
/// matches, and the circuits match each other.
pub(crate) fn prove_owner_appearance(
    path: &Path,
    owner: Uuid,
    stored: &[u8],
    circuits: usize,
) -> Result<Vec<Vec<u8>>, String> {
    let bytes =
        read_capture_file(path)?.ok_or_else(|| format!("could not read {}", path.display()))?;
    let records =
        ferroan_capture::read_complete_prefix(&bytes).map_err(|error| error.to_string())?;
    appearance_bodies(&records, owner, stored, circuits)
}

fn appearance_bodies(
    records: &[Record],
    owner: Uuid,
    stored: &[u8],
    circuits: usize,
) -> Result<Vec<Vec<u8>>, String> {
    let mut grouped: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut current: Option<usize> = None;
    for record in records {
        if record.kind != Kind::UdpIn && record.kind != Kind::UdpOut {
            continue;
        }
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if packet.flags & PacketFlags::RESENT != 0 {
            continue;
        }
        if record.kind == Kind::UdpIn && packet.id == UseCircuitCode::ID {
            let message = packet
                .decode::<UseCircuitCode>()
                .map_err(|_| "a UseCircuitCode did not decode".to_string())?;
            if message.circuit_code.id == owner {
                grouped.push(Vec::new());
                current = Some(grouped.len() - 1);
            }
        } else if record.kind == Kind::UdpOut && packet.id == AvatarAppearance::ID {
            let message = packet
                .decode::<AvatarAppearance>()
                .map_err(|_| "an AvatarAppearance did not decode".to_string())?;
            if message.sender.id != owner {
                continue;
            }
            let Some(index) = current else {
                return Err(
                    "AvatarAppearance arrived before UseCircuitCode opened the login".to_string(),
                );
            };
            let params: Vec<u8> = message
                .visual_param
                .iter()
                .map(|param| param.param_value)
                .collect();
            if params.as_slice() != stored {
                return Err(
                    "AvatarAppearance visual parameters are not the stored appearance".to_string(),
                );
            }
            grouped[index].push(packet.body);
        }
    }
    if grouped.len() != circuits {
        return Err(format!(
            "expected {circuits} login circuits, saw {}",
            grouped.len()
        ));
    }
    let mut bodies = Vec::new();
    for (index, group) in grouped.iter().enumerate() {
        let Some(first) = group.first() else {
            return Err(format!(
                "login circuit {} sent no AvatarAppearance for the estate owner",
                index + 1
            ));
        };
        if group.iter().any(|body| body != first) {
            return Err(format!(
                "login circuit {} sent differing AvatarAppearance bodies",
                index + 1
            ));
        }
        bodies.push(first.clone());
    }
    if bodies.windows(2).any(|pair| pair[0] != pair[1]) {
        return Err("AvatarAppearance bodies differ across logins".to_string());
    }
    Ok(bodies)
}

fn owner_appearances(bytes: &[u8], owner: Uuid) -> Result<Option<Vec<AvatarAppearance>>, String> {
    if bytes.len() < CAPTURE_MAGIC.len() {
        return Ok(None);
    }
    if &bytes[..CAPTURE_MAGIC.len()] != CAPTURE_MAGIC {
        return Err("capture magic is not FERROCAP1".to_string());
    }
    let records =
        ferroan_capture::read_complete_prefix(bytes).map_err(|error| error.to_string())?;
    Ok(Some(owner_from_records(&records, owner)?))
}

fn owner_from_records(
    records: &[ferroan_capture::Record],
    owner: Uuid,
) -> Result<Vec<AvatarAppearance>, String> {
    let mut found = Vec::new();
    for packet in outgoing(records) {
        if packet.id != AvatarAppearance::ID {
            continue;
        }
        let message = packet
            .decode::<AvatarAppearance>()
            .map_err(|_| "an AvatarAppearance did not decode".to_string())?;
        if message.sender.id == owner {
            found.push(message);
        }
    }
    Ok(found)
}

fn appearance_digest(message: &AvatarAppearance) -> String {
    let encoded = body(message);
    let hash = Sha256::digest(&encoded);
    let hover = match message.appearance_hover.first() {
        Some(block) => format!("{}", block.hover_height.z),
        None => "none".to_string(),
    };
    let cof = match message.appearance_data.first() {
        Some(block) => block.cof_version.to_string(),
        None => "none".to_string(),
    };
    format!(
        "sha256={hash:x} texture={} params={} hover={hover} appearance_data={} cof={cof}",
        message.object_data.texture_entry.len(),
        message.visual_param.len(),
        message.appearance_data.len()
    )
}

/// End of the last complete record. A short tail stays in the first login.
pub(crate) fn complete_end(bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() < CAPTURE_MAGIC.len() || &bytes[..CAPTURE_MAGIC.len()] != CAPTURE_MAGIC {
        return Err("capture magic is not FERROCAP1".to_string());
    }
    let mut index = CAPTURE_MAGIC.len();
    while bytes.len().saturating_sub(index) >= 13 {
        let mut len_buf = [0u8; 4];
        len_buf.copy_from_slice(&bytes[index + 9..index + 13]);
        let len = u32::from_le_bytes(len_buf) as usize;
        if len > ferroan_http::MAX_QUERY_BYTES {
            return Err(format!(
                "capture record exceeds http.query-bytes ({} bytes)",
                ferroan_http::MAX_QUERY_BYTES
            ));
        }
        let Some(end) = index
            .checked_add(13)
            .and_then(|start| start.checked_add(len))
        else {
            return Err("capture record length overflows".to_string());
        };
        if end > bytes.len() {
            break;
        }
        index = end;
    }
    Ok(index)
}

/// A redacted update with the local id, the collision plane, the avatar's whole
/// position and the time dilation masked.
///
/// The collision plane is masked because the two sides do not read the same
/// engine: the shipped C# region takes ubODE and Ferroan takes Jolt, so each
/// writes its own character's lowest feet contact (`ScenePresence.cs`
/// 5726-5739) and the two differ in their low digits - [`judged_plane`] states
/// the rule each must satisfy instead of comparing bytes across it.
///
/// The position is masked beside it, and Q924 measured why rather than assuming
/// it. `LLClientView.cs` 7049 writes `presence.OffsetPosition` into the block,
/// so the field is wherever the engine in front of it left the character. The
/// fixture and a fresh C# run at the pin under the shipped selection both carry
/// X and Y **128.0 exactly** on all five of its blocks; Ferroan's Jolt characters
/// do not. They settle to within a millimetre of the spawn on whichever side
/// their own contact leaves them, and the settle does not repeat from run to run:
/// across three shipped-selection runs the owner's contact normal was
/// bit-identical in all three while its settled X and Y were 127.99950408935547
/// in one and 128.00015258789062 in the other two, against the 26 mm
/// [`parcel_hide_capture`](super::parcel_hide_capture) folds on a seven-degree
/// one. No C# recording can witness that settle, so the field is folded and the
/// difference named in the report line rather than fitted to. What witnesses the
/// horizontal instead is the position this same function folds, bounded twice
/// over and never compared between the servers. [`judge_settle`] requires every
/// full block's X and Y to sit within [`SETTLE_BOUND`] of [`SPAWN`], so a
/// character that drifted off the spawn is refused. [`judge_minimap`] then
/// requires every minimap dot to be the byte the pin's formula truncates that
/// dot's own avatar's last reported position to, or - on an axis whose reported
/// coordinate lies within [`CELL_BORDER_BAND`] of a border - the byte of the
/// cell beside it: the spawn's Y is a cell edge and `LLClientView.cs` 4866
/// truncates the byte, so an avatar that settles below sends 127 where the pin's
/// capsule sends 128, and neither cell is wrong. The dot and the report are not
/// one position - a resting character still creeps by less than a report's
/// threshold, and the two readings can fall on opposite sides of that edge - so
/// the band is what stands between them, and it is a hundredth of a cell and not
/// a cell: the row is still a consequence of where the avatar stands and not a
/// field either server may choose.
///
/// Z had been folded on its own before this, for two reasons that still hold:
/// the Ferroan home store has no terrain row, and C#'s landing ray cast stacks
/// the second avatar on the first, which the stand-in does not. Both are inside
/// the vector now.
///
/// The region word is `Scene.TimeDilation`, the physics scene's: the Ferroan
/// region writes the Jolt window (`JoltScene.NoteDilationSample`), which drops
/// below 1 whenever a heartbeat runs late, so it is a timing value.
fn masked_full(update: &ObjectUpdate) -> ObjectUpdate {
    let mut update = update.clone();
    update.region_data.time_dilation = u16::MAX;
    let block = &mut update.object_data[0];
    block.id = 0;
    if block.object_data.len() == 76 {
        block.object_data[PLANE].copy_from_slice(&UNIT_W);
        block.object_data[POSITION].fill(0);
    }
    update
}

/// The name replies for one id. Each must carry that one block.
fn replies_for(names: &[Seen<UUIDNameReply>], id: Uuid) -> Vec<&Seen<UUIDNameReply>> {
    names
        .iter()
        .filter(|seen| {
            seen.message
                .uuid_name_block
                .iter()
                .any(|block| block.id == id)
        })
        .collect()
}

/// `UUIDNameReply` for the other bot on each circuit and for the unknown id
/// once its miss is cached, against `fixtures/avatars/names.cap`: one reply
/// each, the C# body once redacted, the C# header flags, and the account
/// names (or `Unknown` and the id) raw.
fn compare_names(
    csharp: &AvatarPackets,
    ferroan: &AvatarPackets,
    redacted: &AvatarPackets,
    agents: [(Uuid, (&str, &str)); 2],
) -> Result<usize, String> {
    let unknown = UNKNOWN_NAME_ID.to_string();
    let mut compared = 0;
    for (id, names) in [
        agents[0],
        agents[1],
        (UNKNOWN_NAME_ID, ("Unknown", unknown.as_str())),
    ] {
        // The second bot's first request for the unknown id can come after
        // the owner's miss is cached, and is then answered too (TB89).
        let most = if id == UNKNOWN_NAME_ID { 2 } else { 1 };
        let reference = replies_for(&csharp.names, id);
        let Some(reference) = reference.first().filter(|_| reference.len() <= most) else {
            return Err(format!(
                "the C# capture has {} UUIDNameReply for {id}, not 1 to {most}",
                reference.len()
            ));
        };
        let sent = replies_for(&ferroan.names, id);
        let redacted_sent = replies_for(&redacted.names, id);
        if sent.is_empty() || sent.len() > most {
            return Err(format!(
                "Ferroan sent {} UUIDNameReply for {id}, not 1 to {most}",
                sent.len()
            ));
        }
        if redacted_sent.len() != sent.len() {
            return Err("redaction changed which name replies the run holds".into());
        }
        for (sent, redacted_sent) in sent.iter().zip(&redacted_sent) {
            let block = &sent.message.uuid_name_block;
            let want = (str_field(names.0), str_field(names.1));
            if block.len() != 1 || (block[0].first_name.clone(), block[0].last_name.clone()) != want
            {
                return Err(format!(
                    "Ferroan's UUIDNameReply for {id} does not carry {names:?}"
                ));
            }
            if sent.flags & 0xc0 != reference.flags & 0xc0 {
                return Err(format!(
                    "the UUIDNameReply header for {id} differs from the C# capture"
                ));
            }
            if body(&redacted_sent.message) != body(&reference.message) {
                return Err(format!(
                    "the UUIDNameReply for {id} differs from the C# capture"
                ));
            }
            compared += 1;
        }
    }
    Ok(compared)
}

fn name_value(first: &str, last: &str) -> Vec<u8> {
    str_field(&format!(
        "FirstName STRING RW SV {first}\nLastName STRING RW SV {last}\nTitle STRING RW SV "
    ))
}

/// Ferroan's packets about the owner and the second bot against C#'s.
/// `physics` is the run's own selection, and it decides which collision-plane
/// shape is a bug: [`judged_plane`]. A run whose log named the other owner is
/// refused before this is reached, at
/// [`require_pose_owner`](crate::live::require_pose_owner), so the selection and
/// the engine that ran cannot disagree here.
pub(super) fn compare_avatars(
    directory: &Path,
    physics: crate::live_args::Physics,
) -> Result<String, String> {
    let live = super::login_capture::records(&directory.join("capture-udp.cap"))?;
    let redacted = redact_records(&live).map_err(|error| error.to_string())?;
    let fixture =
        super::login_capture::records(&crate::repo_root().join("fixtures/avatars/avatars.cap"))?;
    let owner = Uuid::parse_str(crate::live::ESTATE_OWNER)
        .map_err(|_| "estate owner is not a uuid".to_string())?;
    let chat = Uuid::parse_str(crate::live::CHAT_USER)
        .map_err(|_| "chat user is not a uuid".to_string())?;
    let agents = [owner, chat];
    let csharp = avatar_packets(&fixture, &agents)?;
    let ferroan = avatar_packets(&live, &agents)?;
    let ferroan_redacted = avatar_packets(&redacted, &agents)?;
    if ferroan_redacted.fulls.len() != ferroan.fulls.len() {
        return Err("redaction changed which avatar updates the run holds".into());
    }
    let mut local_ids = Vec::new();
    let mut measured_planes = 0usize;
    for (agent, names) in [(owner, ("Test", "User")), (chat, ("Chat", "Bot"))] {
        let reference = csharp
            .fulls
            .iter()
            .find(|seen| seen.message.object_data[0].full_id == agent)
            .ok_or("the C# capture has no full update for a harness avatar")?;
        // The bound on the position this comparison folds, applied to the
        // reference too: the pin's capsule does not creep, so its blocks sit on
        // the spawn and the bound costs C# nothing.
        let reference_block: &[u8] = reference
            .message
            .object_data
            .first()
            .map_or(&[], |block| &block.object_data);
        judge_settle("the C# capture", reference_block)?;
        let reference_body = body(&masked_full(&reference.message));
        let own: Vec<_> = ferroan
            .fulls
            .iter()
            .zip(&ferroan_redacted.fulls)
            .filter(|(seen, _)| seen.message.object_data[0].full_id == agent)
            .collect();
        // Its own viewer, then the other one.
        if own.len() < 2 {
            return Err(format!(
                "Ferroan sent {} full update(s) of a harness avatar; its own viewer and the other bot each need one",
                own.len()
            ));
        }
        let local_id = own[0].0.message.object_data[0].id;
        for (seen, redacted) in &own {
            let block = &seen.message.object_data[0];
            if seen.flags & 0xc0 != reference.flags & 0xc0 || seen.flags & 0xc0 != 0xc0 {
                return Err("an avatar ObjectUpdate is not reliable and zero-coded".into());
            }
            if block.id != local_id {
                return Err("one avatar's full updates carry different local ids".into());
            }
            if block.name_value != name_value(names.0, names.1) {
                return Err("an avatar ObjectUpdate does not name its harness account".into());
            }
            measured_planes += usize::from(judged_plane(&block.object_data, physics)?);
            judge_settle("Ferroan", &block.object_data)?;
            if body(&masked_full(&redacted.message)) != reference_body {
                return Err(
                    "an avatar ObjectUpdate differs from the C# capture past the local id, the collision plane, the avatar's position and the time dilation"
                        .into(),
                );
            }
        }
        local_ids.push(local_id);
        let reference = csharp
            .appearances
            .iter()
            .find(|seen| seen.message.sender.id == agent)
            .ok_or("the C# capture has no appearance for a harness avatar")?;
        let reference_body = body(&reference.message);
        let sent: Vec<_> = ferroan_redacted
            .appearances
            .iter()
            .filter(|seen| seen.message.sender.id == agent)
            .collect();
        if sent.len() < 2 {
            return Err(format!(
                "Ferroan sent {} appearance(s) of a harness avatar; its own viewer and the other bot each need one",
                sent.len()
            ));
        }
        for seen in sent {
            if seen.flags & 0xc0 != reference.flags & 0xc0 {
                return Err("an AvatarAppearance header differs from the C# capture".into());
            }
            if body(&seen.message) != reference_body {
                return Err("an AvatarAppearance differs from the C# capture".into());
            }
        }
    }
    // A run whose selection resolves to a character engine has to show one.
    // Every plane in it may lawfully be the pin's `Vector4.UnitW` - the contact
    // list is empty before an avatar lands, and a crossed avatar is put back to
    // it - so no single block owes a measurement. The run does: the fixture this
    // comparison is taken against carries one per avatar, and an engine that
    // answered no contact for either of them over a whole login and a walk would
    // be a region with no physics module wearing the characters' line.
    if !physics.is_basic() && measured_planes == 0 {
        return Err(format!(
            "no avatar ObjectUpdate in this {} run carries a collision plane, so the engine \
             the run's log named reported no contact for either avatar",
            physics.label()
        ));
    }
    if local_ids[0] == local_ids[1] {
        return Err("the two avatars share a local id".into());
    }
    // The second bot leaves first; the owner sees it go.
    let reference = csharp
        .kills
        .first()
        .ok_or("the C# capture has no KillObject")?;
    let mut reference_kill = reference.message.clone();
    reference_kill
        .object_data
        .iter_mut()
        .for_each(|block| block.id = 0);
    let kills: Vec<_> = ferroan
        .kills
        .iter()
        .filter(|seen| {
            seen.message
                .object_data
                .iter()
                .any(|block| block.id == local_ids[1])
        })
        .collect();
    if kills.len() != 1 {
        return Err(format!(
            "Ferroan sent {} KillObject(s) for the second bot's local id; the owner needs one",
            kills.len()
        ));
    }
    let mut kill = kills[0].message.clone();
    kill.object_data.iter_mut().for_each(|block| block.id = 0);
    if kills[0].flags & 0xc0 != reference.flags & 0xc0 || body(&kill) != body(&reference_kill) {
        return Err("the KillObject differs from the C# capture past the local id".into());
    }
    let named =
        super::login_capture::records(&crate::repo_root().join("fixtures/avatars/names.cap"))?;
    let named = avatar_packets(&named, &agents)?;
    let names = compare_names(
        &named,
        &ferroan,
        &ferroan_redacted,
        [(owner, ("Test", "User")), (chat, ("Chat", "Bot"))],
    )?;
    if ferroan.kills.iter().any(|seen| {
        seen.message
            .object_data
            .iter()
            .any(|block| block.id == local_ids[0])
    }) {
        return Err("Ferroan killed the owner's avatar while it stayed".into());
    }
    let minimap = compare_coarse(
        &csharp.coarse,
        &ferroan_redacted.coarse,
        &ferroan.coarse,
        (&coarse_headers(&fixture), &coarse_headers(&live)),
        owner,
        chat,
    )?;
    // The dots themselves, each server's against that server's own position
    // reports. The raw run, not the redacted one: redaction would leave every
    // AgentID at the placeholder and the dots would then all be matched by the
    // list's order, which is the weaker of the two routes.
    let csharp_rows = judge_minimap(&fixture, "the C# capture", &agents)?;
    let ferroan_rows = judge_minimap(&live, "Ferroan", &agents)?;
    judge_walk("the C# capture", &csharp_rows)?;
    judge_walk("Ferroan", &ferroan_rows)?;
    let dots = format!(
        "{}; {}",
        rows_clause("the C# capture", &csharp_rows),
        rows_clause("Ferroan", &ferroan_rows)
    );
    Ok(format!(
        "{minimap}\nminimap dots: {dots}\navatar bytes: {} full ObjectUpdate, {} AvatarAppearance and {} KillObject match the C# capture with local ids masked, and {names} UUIDNameReply (each bot's name, and the unknown id's cached miss) match fixtures/avatars/names.cap byte for byte; the collision plane, the avatar's position and the region's time dilation are folded (plane: {} measured in this run, every one of them the pin's Vector4.UnitW or a support its MaxSlopeAngle admits with the avatar's own position on the positive side; position: the fixture and a fresh C# run at the pin both carry X and Y 128.0 exactly on all five blocks while this run's characters settle to within a millimetre of the spawn on whichever side their own contact leaves them, that settle not repeating from run to run and now bounded to {} m from the {} spawn on each axis, the bound's reason being the 26 mm the worst measured settle crept (entry 028), and absolute Z comes from the home store's missing terrain row and relative Z from C#'s landing ray cast stacking the newcomer on the other avatar; time dilation: the Jolt window's ratio follows heartbeat timing); known differences: C# can also send the kill to the leaving viewer after its LogoutReply (TB87, racing the circuit close; {} kill(s) in the C# capture), and neither the collision plane's nor the settled position's own bytes are comparable - the shipped C# region reads ubODE (RegionServerDefaults.ini 313) and this {} run reads {}, so the two take a different engine's lowest CharacterFeet contact (ScenePresence.cs 5726-5739) and its own OffsetPosition (LLClientView.cs 7049), the digits and the last millimetre of the settle differing while the rule holds; AvatarAnimation is compared by the animations scenario",
        ferroan.fulls.len(),
        ferroan.appearances.len(),
        kills.len(),
        measured_planes,
        SETTLE_BOUND,
        SPAWN[0],
        csharp.kills.len(),
        physics.label(),
        if physics.is_basic() {
            "the stand-in"
        } else {
            "the Jolt characters"
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixture_owner_avatar_appearance_has_a_digest() {
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let line = login_appearance_line(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
            owner,
        )
        .unwrap();
        assert!(line.contains(&owner.to_string()));
        assert!(line.contains("sha256="));
        assert!(line.contains("texture="));
        assert!(line.starts_with("appearance:"));
    }

    /// The committed C# run: both bots' full updates and appearances, the
    /// kill of the second bot, and the minimap lists around its walk.
    #[test]
    fn the_csharp_capture_has_both_avatars_and_the_kill() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let found = avatar_packets(&records, &[owner, chat]).unwrap();
        for agent in [owner, chat] {
            assert!(
                found
                    .fulls
                    .iter()
                    .filter(|seen| seen.message.object_data[0].full_id == agent)
                    .count()
                    >= 2
            );
            assert!(
                found
                    .appearances
                    .iter()
                    .filter(|seen| seen.message.sender.id == agent)
                    .count()
                    >= 2
            );
        }
        let chat_id = found
            .fulls
            .iter()
            .find(|seen| seen.message.object_data[0].full_id == chat)
            .unwrap()
            .message
            .object_data[0]
            .id;
        // The owner's kill of the second bot. C#'s kill to the leaving viewer
        // after its LogoutReply (TB87) races the bot closing its circuit and
        // is not in this recording.
        assert_eq!(found.kills.len(), 1);
        for kill in &found.kills {
            assert_eq!(kill.flags & 0xc0, PacketFlags::RELIABLE);
            assert_eq!(kill.message.object_data.len(), 1);
            assert_eq!(kill.message.object_data[0].id, chat_id);
        }
        for full in &found.fulls {
            assert_eq!(full.flags & 0xc0, 0xc0);
        }
        // Two lists of both avatars to each viewer, then the owner alone.
        assert!(
            coarse_headers(&records)
                .iter()
                .all(|header| *header == (0, 0))
        );
        let lists: Vec<_> = found
            .coarse
            .iter()
            .map(|seen| {
                let message = &seen.message;
                (
                    message.agent_data.len(),
                    message.index.you,
                    message.index.prey,
                )
            })
            .collect();
        assert_eq!(
            lists,
            [(2, 0, -1), (2, 1, -1), (2, 0, -1), (2, 1, -1), (1, 0, -1)]
        );
        let cells: Vec<_> = found.coarse[2]
            .message
            .location
            .iter()
            .map(|location| (location.x, location.y, location.z))
            .collect();
        assert_eq!(cells, [(127, 128, 6), (132, 128, 6)]);
        assert!(compare_coarse(&found.coarse, &found.coarse, &[], (&[], &[]), owner, chat).is_ok());
    }

    /// Q924: the fixture the shipped selection answers carries measured collision
    /// planes, so [`judged_plane`] has to admit them and the selection that
    /// refuses them has to be BasicPhysics alone.
    ///
    /// The bytes are the pin's `PhysicsCollisionUpdate` output (`ScenePresence.cs`
    /// 5705-5743) twice over: three of the five full blocks carry
    /// `Vector4.UnitW` because the character reported no feet contact yet, and
    /// two carry the lowest one's own surface. A fresh C# run at the pin with no
    /// `--physics` flag sends the same two, so this is the answer the shipped
    /// selection gives and not an artefact of how the fixture was recorded.
    #[test]
    fn the_fixture_plans_are_supports_and_only_basicphysics_refuses_them() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let found = avatar_packets(&records, &[owner, chat]).unwrap();
        let mut measured = 0;
        for seen in &found.fulls {
            let block = &seen.message.object_data[0];
            assert_eq!(block.object_data.len(), 76, "the full avatar block");
            let shipped = judged_plane(&block.object_data, crate::live_args::Physics::Shipped);
            let basic = judged_plane(&block.object_data, crate::live_args::Physics::Basic);
            if shipped.unwrap() {
                measured += 1;
                // The stand-in is never told of a contact, so the same block is
                // the bug under that selection.
                assert!(basic.is_err(), "BasicPhysics admitted a measured plane");
            } else {
                assert!(basic.is_ok(), "BasicPhysics refused Vector4.UnitW");
            }
        }
        // One measured plane per harness avatar, and the two the fixture holds.
        let planes: Vec<[u8; 16]> = found
            .fulls
            .iter()
            .map(|seen| {
                seen.message.object_data[0].object_data[PLANE]
                    .try_into()
                    .unwrap()
            })
            .filter(|raw| *raw != UNIT_W)
            .collect();
        assert_eq!(measured, planes.len());
        assert_eq!(
            planes,
            [
                // (-0, -0, 1, 26.300724) at position Z 28.1318245: the second
                // bot's feet, stacked 2.0 m above the owner's.
                [
                    0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x80, 0x3f, 0xe2,
                    0x67, 0xd2, 0x41,
                ],
                // (0.00999922864, 0.00999922864, 0.999899983, 27.5573025) at
                // position Z 26.016367: the owner's own ground.
                [
                    0xce, 0xd3, 0x23, 0x3c, 0xce, 0xd3, 0x23, 0x3c, 0x72, 0xf9, 0x7f, 0x3f, 0x5b,
                    0x75, 0xdc, 0x41,
                ],
            ],
            "the fixture's measured collision planes, in recording order"
        );
    }

    /// Q910 FIX 4: the bystander's full block reads a cache, and the recording
    /// shows that cache moving under an avatar that never walked.
    ///
    /// The encoder writes `data.OffsetPosition` (`LLClientView.cs` 7529, inside
    /// `CreateAvatarUpdateBlock` at 7507), the property returns the cached `m_pos`
    /// and nothing else (`ScenePresence.cs` 856-858), and the cache is written by a
    /// read of `AbsolutePosition` alone (784-790), which takes
    /// `PhysicsActor.Position` once an actor exists (5548-5560). The physics thread
    /// moves the actor without writing the cache (`JoltScene.cs` 3214 into
    /// `JoltCharacter.cs` 186 at Pin10), so two full blocks of one avatar need not
    /// carry one number.
    ///
    /// They do not. The owner's own block at its arrival says `25.960001` and the
    /// block sent about it later says `26.016367`, 0.056366 m apart. The second
    /// bot's says `27.960001` at its arrival - the 2.0 m the landing ray stacks it
    /// at, [recorded here](../../fixtures/avatars/README.md) - and `28.131824`
    /// 258 ms later, 0.171823 m further. Every block carries a zero velocity, so
    /// none of the movement is a walk.
    ///
    /// This is the field Q910's account has to describe, and it is not a number
    /// that rig can assert: the fixture is Pin8 `c401bceecd` on ubODE rather than
    /// the pin Q910 stands on. The bystander expectation stays on
    /// `fixtures/arrival-centre/exchanges.json`, the Pin10 Jolt capture.
    ///
    /// **What the file does not say, and where the circuit in the messages below
    /// comes from.** `avatars.cap` carries no endpoint: a `FERROCAP1` record is
    /// `kind`, `time_ms` and `bytes`
    /// (`crates/ferroan-capture/src/format.rs` 53-57), and the capture patch says
    /// of `DatagramCapture` that "The socket address is not written"
    /// (`tools/capture/tranquillity-capture.patch` 21). So no assertion here
    /// decodes a circuit, and the two messages below do not claim to: which
    /// circuit took each block is
    /// [`fixtures/avatars/README.md`](../../fixtures/avatars/README.md) 5's account
    /// of the run, which they name. What the decode witnesses is the blocks
    /// themselves -- their order, their numbers and their zero velocities.
    #[test]
    fn the_csharp_bystander_block_is_a_cache_that_moves() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let found = avatar_packets(&records, &[owner, chat]).unwrap();
        // Each agent's blocks in recording order, the position and the velocity the
        // 76-byte avatar block carries at `LLClientView.cs` 7527-7530.
        type Block = ([f32; 3], [f32; 3]);
        let mut per_agent: Vec<(Uuid, Vec<Block>)> = Vec::new();
        for seen in &found.fulls {
            let block = &seen.message.object_data[0];
            let data = &block.object_data;
            assert_eq!(data.len(), 76, "the full avatar block");
            let float_at =
                |from: usize| f32::from_le_bytes(data[from..from + 4].try_into().unwrap());
            let position = [float_at(16), float_at(20), float_at(24)];
            let velocity = [float_at(28), float_at(32), float_at(36)];
            match per_agent
                .iter_mut()
                .find(|(agent, _)| *agent == block.full_id)
            {
                Some((_, blocks)) => blocks.push((position, velocity)),
                None => per_agent.push((block.full_id, vec![(position, velocity)])),
            }
        }
        let heights = |agent: Uuid| -> Vec<f32> {
            per_agent
                .iter()
                .find(|(found_agent, _)| *found_agent == agent)
                .map(|(_, blocks)| blocks.iter().map(|(position, _)| position[2]).collect())
                // An agent with no block reads as an empty list, which the
                // assertions below fail on with their own literals.
                .unwrap_or_default()
        };
        assert_eq!(
            heights(owner),
            [25.960001, 26.016367],
            "the owner's own block and the one sent about it on another circuit, \
             which circuit being fixtures/avatars/README.md 5's account of the run \
             and not a decode: the file carries no endpoint"
        );
        assert_eq!(
            heights(chat),
            [27.960001, 27.960001, 28.131824],
            "the second bot's block on both circuits at its arrival and the one \
             the owner's `SendInitialData` sent later (fixtures/avatars/README.md 5; \
             the file itself carries no endpoint)"
        );
        for (agent, blocks) in &per_agent {
            for (position, velocity) in blocks {
                assert_eq!(position[0], 128.0, "{agent}: x");
                assert_eq!(position[1], 128.0, "{agent}: y");
                assert_eq!(
                    *velocity, [0.0; 3],
                    "{agent}: no movement here is a walk, so every difference in \
                     z is the physics thread moving the actor under the cache"
                );
            }
        }
    }

    /// The compare fails when a list carries the wrong `You` or a reliable
    /// header, or when a raw list names the avatars in the wrong order. The
    /// dots are not this function's to judge: [`judge_dot`] carries that, and
    /// `a_dot_one_row_off_its_own_avatar_is_refused` witnesses it.
    #[test]
    fn the_minimap_compare_catches_a_wrong_index_or_header() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let found = avatar_packets(&records, &[owner, chat]).unwrap();
        let mut wrong = found
            .coarse
            .iter()
            .map(|seen| Seen {
                flags: seen.flags,
                message: seen.message.clone(),
            })
            .collect::<Vec<_>>();
        wrong[1].message.index.you = 0;
        wrong[3].message.index.you = 0;
        assert!(compare_coarse(&found.coarse, &wrong, &[], (&[], &[]), owner, chat).is_err());
        assert!(
            compare_coarse(
                &found.coarse,
                &found.coarse,
                &[],
                (&[], &[(0x40, 0)]),
                owner,
                chat
            )
            .is_err()
        );
        let mut swapped = found.coarse[0].message.clone();
        swapped.agent_data = vec![
            ferroan_protocol::msgs::coarse_location_update::AgentData { agent_id: chat },
            ferroan_protocol::msgs::coarse_location_update::AgentData { agent_id: owner },
        ];
        let swapped = [Seen {
            flags: 0,
            message: swapped,
        }];
        assert!(
            compare_coarse(
                &found.coarse,
                &found.coarse,
                &swapped,
                (&[], &[]),
                owner,
                chat
            )
            .is_err()
        );
    }

    /// A frame boundary between the second bot's UseCircuitCode and its
    /// arrival sends its viewer the owner alone with `You` -1. That list is
    /// allowed on either side and is not a fourth kind.
    #[test]
    fn a_list_before_the_arrival_is_not_a_kind() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let found = avatar_packets(&records, &[owner, chat]).unwrap();
        let alone = found
            .coarse
            .iter()
            .find(|seen| seen.message.agent_data.len() == 1)
            .unwrap();
        let mut early = alone.message.clone();
        early.index.you = -1;
        let mut ferroan = vec![Seen {
            flags: 0,
            message: early.clone(),
        }];
        ferroan.extend(found.coarse.iter().map(|seen| Seen {
            flags: seen.flags,
            message: seen.message.clone(),
        }));
        let mut raw_early = early;
        raw_early.agent_data[0].agent_id = owner;
        let raw = [Seen {
            flags: 0,
            message: raw_early,
        }];
        assert!(compare_coarse(&ferroan, &ferroan, &raw, (&[], &[]), owner, chat).is_ok());
        assert!(compare_coarse(&found.coarse, &ferroan, &raw, (&[], &[]), owner, chat).is_ok());
        assert!(compare_coarse(&ferroan, &found.coarse, &[], (&[], &[]), owner, chat).is_ok());
    }

    /// A report standing in for one a packet carried: at rest, at the spawn.
    fn settled(position: [f32; 3]) -> Report {
        Report {
            agent: Some(Uuid::nil()),
            local_id: 1,
            position,
            at_rest: true,
        }
    }

    /// A dot one row off the cell its own avatar's last report truncates to is
    /// refused when the reported coordinate is a whole metre from the border the
    /// two would share, and the refusal carries both values: the cell on the
    /// wire and the cell the position gives.
    #[test]
    fn a_dot_one_row_off_its_own_avatar_is_refused() {
        let report = settled([128.0, 128.0, 26.0]);
        // The spawn's Y is exactly a cell edge, and 128.0 truncates to 128. Row
        // 129 shares its border with 128 at 129.0, a metre from the reported
        // 128.0 and so far outside the band.
        assert_eq!(dot_cell(report.position, REGION_METRES), [128, 128]);
        let error = judge_dot("Ferroan", Uuid::nil(), [128, 129, 6], &report)
            .expect_err("a dot one row off its own avatar's cell must be refused");
        assert!(error.contains("(128, 129)"), "the wire's cell: {error}");
        assert!(error.contains("(128, 128)"), "the position's cell: {error}");
        assert!(error.contains("0.01"), "the band: {error}");
        // The same row off on X is refused too, and by the same line.
        assert!(judge_dot("Ferroan", Uuid::nil(), [129, 128, 6], &report).is_err());
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [128, 128, 6], &report),
            Ok(true),
            "the cell the position truncates to is agreed exactly, not by the band"
        );
    }

    /// The spawn lies exactly on a cell border and a resting character still
    /// creeps, so the dot and the report are not one position: the merge queue
    /// reported 128, 128 and sent a dot at 127, 127 because the true position
    /// was a hair below 128. Both cells are then right, the dot is admitted
    /// through the band, and the run's own line counts it as admitted rather
    /// than as agreed.
    #[test]
    fn a_dot_in_the_cell_below_a_report_on_the_border_passes() {
        let report = settled([128.0, 128.0, 26.0]);
        assert_eq!(dot_cell(report.position, REGION_METRES), [128, 128]);
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [127, 127, 6], &report),
            Ok(false),
            "the case the merge queue failed on: both axes one cell below a report on the \
             border"
        );
        // A hair above the border reads the same way.
        let hair = settled([128.0004, 128.0004, 26.0]);
        assert_eq!(dot_cell(hair.position, REGION_METRES), [128, 128]);
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [127, 128, 6], &hair),
            Ok(false)
        );
        // 20 mm above the border is outside a 10 mm band, and the dot below is
        // then refused: the band is a hundredth of a cell and not a cell.
        let far = settled([128.02, 128.02, 26.0]);
        assert_eq!(dot_cell(far.position, REGION_METRES), [128, 128]);
        let error = judge_dot("Ferroan", Uuid::nil(), [127, 127, 6], &far)
            .expect_err("128.02 is 20 mm from the border, outside the 10 mm band");
        assert!(error.contains("0.02"), "the distance: {error}");
        assert!(error.contains("(127, 127)"), "the wire's cell: {error}");
        assert!(error.contains("(128, 128)"), "the position's cell: {error}");
    }

    /// A dot two cells away is refused however close the report sits to a
    /// border: the band admits the neighbouring cell and nothing wider.
    #[test]
    fn a_dot_two_cells_away_is_refused() {
        let report = settled([128.0, 128.0, 26.0]);
        let error = judge_dot("Ferroan", Uuid::nil(), [126, 127, 6], &report)
            .expect_err("two cells away on X, with Y agreeing");
        assert!(error.contains("2 cells"), "the distance in cells: {error}");
        // Both axes two cells off, and one cell the other way.
        assert!(judge_dot("Ferroan", Uuid::nil(), [126, 126, 6], &report).is_err());
        assert!(judge_dot("Ferroan", Uuid::nil(), [130, 128, 6], &report).is_err());
    }

    /// Each axis on its own: a dot whose X is inside the band and whose Y is not
    /// is refused as a whole, because an axis that agrees does not carry the one
    /// that does not.
    #[test]
    fn a_dot_on_the_wrong_axis_is_refused() {
        // X 128.0 sits on a border and truncates to 128; Y 127.5 is half a metre
        // inside its cell and truncates to 127.
        let report = settled([128.0, 127.5, 26.0]);
        assert_eq!(dot_cell(report.position, REGION_METRES), [128, 127]);
        // X one cell below with Y agreeing: inside the band.
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [127, 127, 6], &report),
            Ok(false)
        );
        // Y one cell above: 500 mm from the border it would share, so the whole
        // dot is refused even though its X is inside the band.
        let error = judge_dot("Ferroan", Uuid::nil(), [127, 128, 6], &report)
            .expect_err("the Y axis is half a metre from its border");
        assert!(error.contains("on Y"), "the axis: {error}");
        assert!(error.contains("0.5"), "the distance: {error}");
        // And the cell both axes truncate to is still agreed exactly.
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [128, 127, 6], &report),
            Ok(true)
        );
    }

    /// The pin truncates and does not round: at 127.5 the cell is 127, and a dot
    /// on 128 is half a metre from the border it would share and is refused.
    /// 127.9995 would not witness this, the band admitting 128 there, so the
    /// position far from any border is the one that separates the two.
    #[test]
    fn a_dot_on_the_rounded_cell_is_refused_where_the_pin_truncates() {
        let report = settled([127.5, 127.5, 26.0]);
        assert_eq!(dot_cell(report.position, REGION_METRES), [127, 127]);
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [127, 127, 6], &report),
            Ok(true)
        );
        let error = judge_dot("Ferroan", Uuid::nil(), [128, 127, 6], &report)
            .expect_err("128 is the rounded cell, not the truncated one");
        assert!(error.contains("0.5"), "the distance: {error}");
    }

    /// The spawn's Y is a cell edge and the pin truncates, so an avatar that
    /// settles at 127.9995 sends 127 and a dot on row 127 is right. The cell
    /// above it is admitted through the band now, the reported coordinate lying
    /// 0.5 mm below that border, and the band is what stands between the two.
    #[test]
    fn a_dot_on_row_127_with_the_avatar_at_127_9995_passes() {
        let report = settled([127.9995, 127.9995, 26.0]);
        assert_eq!(dot_cell(report.position, REGION_METRES), [127, 127]);
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [127, 127, 6], &report),
            Ok(true),
            "an avatar at 127.9995 truncates to 127 on both axes"
        );
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [128, 127, 6], &report),
            Ok(false),
            "0.5 mm below the border at 128, inside the 10 mm band"
        );
        assert_eq!(
            judge_dot("Ferroan", Uuid::nil(), [127, 128, 6], &report),
            Ok(false)
        );
    }

    /// The bound on the position [`masked_full`] folds beside the plane: 0.05 m
    /// from the spawn on each axis, the reason being the 26 mm the worst
    /// measured settle crept. 0.06 m is outside it; the measured settle is
    /// inside it, on whichever side the avatar's own contact left it.
    #[test]
    fn a_settle_0_06_m_away_is_refused() {
        let block = |x: f32, y: f32| -> Vec<u8> {
            let mut block = vec![0u8; 76];
            block[POSITION.start..POSITION.start + 4].copy_from_slice(&x.to_le_bytes());
            block[POSITION.start + 4..POSITION.start + 8].copy_from_slice(&y.to_le_bytes());
            block
        };
        judge_settle("Ferroan", &block(SPAWN[0], SPAWN[1]))
            .expect("the spawn itself is inside the bound");
        // The measured settle: under a millimetre on the home ground, and on a
        // side that does not repeat from run to run.
        judge_settle("Ferroan", &block(127.9995, 128.0001))
            .expect("the measured settle is inside the bound");
        let error = judge_settle("Ferroan", &block(SPAWN[0] + 0.06, SPAWN[1]))
            .expect_err("0.06 m east of the spawn is outside the 0.05 m bound");
        assert!(error.contains("X"), "the axis: {error}");
        assert!(error.contains("0.05"), "the bound: {error}");
        // And on the other axis, by the same line.
        assert!(judge_settle("Ferroan", &block(SPAWN[0], SPAWN[1] - 0.06)).is_err());
    }

    /// The committed C# capture judged against itself: the rule fires both ways
    /// on real packets. Two of its five lists were sent while the walker was
    /// still moving and are skipped and counted, not judged; the three after it
    /// came to rest are judged dot for dot, and the walker ends two cells east.
    #[test]
    fn the_csharp_capture_s_own_dots_agree_with_its_own_reports() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let rows = judge_minimap(&records, "the C# capture", &[owner, chat]).unwrap();
        assert_eq!(rows.lists, 5);
        // The walk is 4 m long and a 50-frame boundary falls inside it, so two
        // of the five lists were sent while the walker was still moving. They
        // are skipped and counted, not judged: a dot read against a position
        // that is still changing proves nothing.
        assert_eq!(
            rows.moving, 2,
            "lists skipped while an avatar had not come to rest: {rows:?}"
        );
        assert_eq!(rows.judged, 5, "dots judged: {rows:?}");
        assert_eq!(rows.unmatched, 0);
        // The C# capture is judged by the same function and keeps the exact
        // comparison: not one of its five dots needed the band, every one of
        // them being the truncation of the position its own avatar reported.
        assert_eq!(rows.banded, 0, "dots admitted by the border band: {rows:?}");
        assert_eq!(
            rows.by_order, rows.judged,
            "the scrub replaced every AgentID in the fixture, so every judged dot is \
             matched by the list's own order"
        );
        // The walker's last cell, where the bot's walk ended.
        assert_eq!(rows.last_pair, Some([132, 128, 6]));
        judge_walk("the C# capture", &rows).unwrap();
    }

    /// The band's own count, witnessed through [`judge_minimap`] and not only
    /// through the refusal the band can make: a dot it admits is counted as
    /// admitted and printed as admitted, so neither the count nor the clause
    /// that prints it can go missing behind a capture whose count is 0. The
    /// fixture's one-avatar list carries the owner alone on row 128, and the
    /// owner's own last report sits at Y 128.0 - exactly on the border rows 127
    /// and 128 share - so moving that dot one row down is the case the band
    /// exists for. The list names its agent instead of leaning on the redacted
    /// order, so the dot is judged against the owner's own report.
    #[test]
    fn a_dot_the_band_admits_is_counted_and_printed() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();

        // Every list the capture sent is set aside, and the blocks that carry
        // its reports are kept; the owner's alone is the one rebuilt.
        let mut kept: Vec<Record> = Vec::new();
        let mut alone: Option<CoarseLocationUpdate> = None;
        for record in &records {
            let list = outgoing(std::slice::from_ref(record))
                .into_iter()
                .find(|packet| packet.id == CoarseLocationUpdate::ID)
                .map(|packet| packet.decode::<CoarseLocationUpdate>().unwrap());
            match list {
                Some(message) if message.location.len() == 1 => {
                    assert!(alone.is_none(), "the capture sent two one-avatar lists");
                    alone = Some(message);
                }
                Some(_) => {}
                None => kept.push(record.clone()),
            }
        }
        let mut alone = alone.expect("the capture's owner-alone list");
        assert_eq!(alone.location[0].y, 128, "the owner alone on row 128");
        // One row below a position that lies exactly on that border.
        alone.location[0].y = 127;
        alone.agent_data =
            vec![ferroan_protocol::msgs::coarse_location_update::AgentData { agent_id: owner }];
        let mut one = kept;
        one.push(record(Kind::UdpOut, datagram(&alone)));

        let rows = judge_minimap(&one, "Ferroan", &[owner, chat]).unwrap();
        assert_eq!(rows.lists, 1, "{rows:?}");
        assert_eq!(rows.judged, 1, "{rows:?}");
        assert_eq!(
            rows.banded, 1,
            "the dot the band admitted must be counted and not only admitted: {rows:?}"
        );
        assert_eq!(rows.by_order, 0, "the list names its agent: {rows:?}");
        assert_eq!(
            rows.moving, 0,
            "every report reads the zero velocity: {rows:?}"
        );
        assert_eq!(rows.unmatched, 0, "{rows:?}");
        // And the run's own line says which of the two happened.
        let clause = rows_clause("Ferroan", &rows);
        assert!(
            clause.contains("1 of them admitted by the 0.01 m band at a cell border"),
            "the clause: {clause}"
        );
    }

    /// One resting avatar terse block carrying `position`, built the way the pin
    /// writes one: the local id at 0..4, the avatar's kind byte 1 at 5, the
    /// position at [`TERSE_POSITION`] and the three velocity words at
    /// [`TERSE_VELOCITY`] each reading [`ZERO_SHORT`], the pin's own zero
    /// (`LLClientView.cs` 7378-7380). The block is
    /// [`ferroan_scene::terse::AVATAR_TERSE_LEN`] bytes and travels in a
    /// datagram of its own; the comparator reads no other field of the packet.
    fn resting_terse(local_id: u32, position: [f32; 3]) -> Record {
        use ferroan_protocol::msgs::improved_terse_object_update::{ObjectData, RegionData};
        let mut block = vec![0u8; ferroan_scene::terse::AVATAR_TERSE_LEN];
        block[0..4].copy_from_slice(&local_id.to_le_bytes());
        block[5] = 1;
        for (index, component) in position.into_iter().enumerate() {
            let at = TERSE_POSITION.start + index * 4;
            block[at..at + 4].copy_from_slice(&component.to_le_bytes());
        }
        block[TERSE_VELOCITY.start..TERSE_VELOCITY.end]
            .copy_from_slice(&[0xff, 0x7f, 0xff, 0x7f, 0xff, 0x7f]);
        let message = ImprovedTerseObjectUpdate {
            region_data: RegionData {
                region_handle: 0,
                time_dilation: 0,
            },
            object_data: vec![ObjectData {
                data: block,
                texture_entry: Vec::new(),
            }],
            omitted_trailing_blocks: 0,
        };
        record(Kind::UdpOut, datagram(&message))
    }

    /// The capture's own records with one resting terse update carrying
    /// `position` inserted before the capture's owner-alone list, and that list
    /// rebuilt carrying `dot` on its one row with the owner named in its
    /// `AgentID`, so the dot is judged against the owner's own report and
    /// against nothing else. Every other record is the capture's: the reports
    /// this walk reads are its own blocks and the inserted block is the only one
    /// that is not, so what these cases witness is the comparator and not the
    /// wire format the block was re-encoded with.
    fn walk_over_the_capture(position: [f32; 3], dot: [u8; 3]) -> Vec<Record> {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/avatars.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();

        // Every list the capture sent is set aside, and the blocks that carry
        // its reports are kept; the owner's alone is the one rebuilt.
        let mut kept: Vec<Record> = Vec::new();
        let mut alone: Option<CoarseLocationUpdate> = None;
        for record in &records {
            let list = outgoing(std::slice::from_ref(record))
                .into_iter()
                .find(|packet| packet.id == CoarseLocationUpdate::ID)
                .map(|packet| packet.decode::<CoarseLocationUpdate>().unwrap());
            match list {
                Some(message) if message.location.len() == 1 => {
                    assert!(alone.is_none(), "the capture sent two one-avatar lists");
                    alone = Some(message);
                }
                Some(_) => {}
                None => kept.push(record.clone()),
            }
        }
        let mut alone = alone.expect("the capture's owner-alone list");

        // A terse block names a local id and no uuid, and only an id the capture
        // has already reported is recorded, so the owner's own id comes from the
        // full block the capture carries for it.
        let mut local_id = None;
        for packet in outgoing(&kept) {
            if packet.id == ObjectUpdate::ID {
                if let Some(report) =
                    full_avatar(&packet, &[owner, chat]).expect("a full block decodes")
                {
                    if report.agent == Some(owner) {
                        local_id = Some(report.local_id);
                    }
                }
            }
        }
        let local_id = local_id.expect("the capture carries a full block for the owner");

        let mut one = kept;
        one.push(resting_terse(local_id, position));
        alone.location[0].x = dot[0];
        alone.location[0].y = dot[1];
        alone.location[0].z = dot[2];
        alone.agent_data =
            vec![ferroan_protocol::msgs::coarse_location_update::AgentData { agent_id: owner }];
        one.push(record(Kind::UdpOut, datagram(&alone)));
        one
    }

    /// The case the independent review reproduced, and the hole it found: a
    /// coordinate that is not a finite number gets no allowance. The wire reader
    /// carries a NaN through (`block_float`), `csharp_byte` maps it to cell 0,
    /// and every comparison the band makes reads false of a NaN, so
    /// `NaN > CELL_BORDER_BAND` is false and a dot one cell away from that 0 was
    /// admitted through the band. The review inserted a resting terse update
    /// carrying Y = NaN before the capture's owner-alone list, set that list's
    /// dot to row 1, and got one admission counted, all five dots passed and the
    /// walk check still passing at cell 132. A coordinate that is not a number
    /// is not a position a dot can be judged against, so the walk fails here and
    /// names the avatar and the value.
    #[test]
    fn a_reported_y_of_nan_is_refused_and_not_banded() {
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let records = walk_over_the_capture([128.0, f32::NAN, 26.0], [128, 1, 6]);
        let error = judge_minimap(&records, "Ferroan", &[owner, chat])
            .expect_err("a reported coordinate that is not a finite number must fail the walk");
        assert!(
            error.contains(&owner.simple().to_string()),
            "the avatar: {error}"
        );
        assert!(error.contains("NaN"), "the value: {error}");
        assert!(error.contains("not a finite number"), "the reason: {error}");
    }

    /// The same refusal on the coordinate the dot never scales. Z reaches no cell
    /// of the comparison and no border, so a dot agreeing with X and Y exactly
    /// was accepted outright against an infinite Z: the hole on this axis is the
    /// acceptance and not the reason, which is why every coordinate the
    /// comparison reads is checked and not only the two it scales.
    #[test]
    fn a_reported_infinite_z_is_refused_where_a_dot_agrees_exactly() {
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let records = walk_over_the_capture([128.0, 128.0, f32::INFINITY], [128, 128, 6]);
        let error = judge_minimap(&records, "Ferroan", &[owner, chat])
            .expect_err("an infinite Z is not a position a dot can be judged against");
        assert!(
            error.contains(&owner.simple().to_string()),
            "the avatar: {error}"
        );
        assert!(error.contains("Z inf"), "the axis and the value: {error}");
        assert!(error.contains("not a finite number"), "the reason: {error}");
    }

    /// The two infinities on the axes the dot does scale. Neither is a NaN, so
    /// the band's own distance reads true of them and the dot was already
    /// refused - but refused as a distance, naming a border an infinite reading
    /// is not near and printing `inf` metres from it. The refusal now names the
    /// coordinate as the reason, on each axis by itself.
    #[test]
    fn a_reported_infinite_coordinate_is_refused_by_its_own_name() {
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        for (axis, position, value) in [
            ("X", [f32::INFINITY, 128.0, 26.0], "X inf"),
            ("Y", [128.0, f32::NEG_INFINITY, 26.0], "Y -inf"),
        ] {
            let records = walk_over_the_capture(position, [128, 128, 6]);
            let error = judge_minimap(&records, "Ferroan", &[owner, chat])
                .expect_err("a coordinate that is not a finite number must fail the walk");
            assert!(
                error.contains(&owner.simple().to_string()),
                "{axis}: the avatar: {error}"
            );
            assert!(
                error.contains(value),
                "{axis}: the axis and the value: {error}"
            );
            assert!(
                error.contains("not a finite number"),
                "{axis}: the reason: {error}"
            );
        }
    }

    /// One `UUIDNameReply` for each bot, on the other's circuit, and one for
    /// the unknown id's second request; none for its first. Each is one
    /// redacted block, reliable and not zero-coded.
    #[test]
    fn the_csharp_capture_names_each_bot_and_the_cached_miss() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/names.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let found = avatar_packets(&records, &[owner, chat]).unwrap();
        assert_eq!(found.names.len(), 3);
        for id in [owner, chat, UNKNOWN_NAME_ID] {
            let [seen] = replies_for(&found.names, id)[..] else {
                panic!("not one reply for {id}");
            };
            assert_eq!(seen.flags & 0xc0, PacketFlags::RELIABLE);
            let block = &seen.message.uuid_name_block;
            assert_eq!(block.len(), 1);
            // The redactor keeps C#'s placeholder for an unknown id (TB89).
            let (first, last) = if id == UNKNOWN_NAME_ID {
                (str_field("Unknown"), str_field(&id.to_string()))
            } else {
                (b"Redacted".to_vec(), b"Redacted".to_vec())
            };
            assert_eq!(block[0].first_name, first);
            assert_eq!(block[0].last_name, last);
        }
    }

    /// The compare refuses a reply with other names, a second reply, and a
    /// missing one.
    #[test]
    fn the_name_compare_catches_a_wrong_or_missing_reply() {
        let records = super::super::login_capture::records(
            &crate::repo_root().join("fixtures/avatars/names.cap"),
        )
        .unwrap();
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let chat = Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let csharp = avatar_packets(&records, &[owner, chat]).unwrap();
        let agents = [(owner, ("Test", "User")), (chat, ("Chat", "Bot"))];
        let unknown = UNKNOWN_NAME_ID.to_string();
        let live = |names: &[(Uuid, &str, &str)]| AvatarPackets {
            names: names
                .iter()
                .map(|(id, first, last)| Seen {
                    flags: PacketFlags::RELIABLE,
                    message: UUIDNameReply {
                        uuid_name_block: vec![
                            ferroan_protocol::msgs::uuid_name_reply::UUIDNameBlock {
                                id: *id,
                                first_name: str_field(first),
                                last_name: str_field(last),
                            },
                        ],
                        ..UUIDNameReply::default()
                    },
                })
                .collect(),
            ..AvatarPackets::default()
        };
        let redact = |packets: &AvatarPackets| AvatarPackets {
            names: packets
                .names
                .iter()
                .map(|seen| {
                    let mut message = seen.message.clone();
                    for block in &mut message.uuid_name_block {
                        if block.id != UNKNOWN_NAME_ID {
                            block.first_name = b"Redacted".to_vec();
                            block.last_name = b"Redacted".to_vec();
                        }
                    }
                    Seen {
                        flags: seen.flags,
                        message,
                    }
                })
                .collect(),
            ..AvatarPackets::default()
        };
        let good = [
            (owner, "Test", "User"),
            (chat, "Chat", "Bot"),
            (UNKNOWN_NAME_ID, "Unknown", unknown.as_str()),
        ];
        let run = live(&good);
        assert_eq!(compare_names(&csharp, &run, &redact(&run), agents), Ok(3));
        let wrong = live(&[good[0], (chat, "Other", "Name"), good[2]]);
        assert!(compare_names(&csharp, &wrong, &redact(&wrong), agents).is_err());
        let twice = live(&[good[0], good[1], good[1], good[2]]);
        // Two for the unknown id is the cached-miss race, and passes.
        let unknown_twice = live(&[good[0], good[1], good[2], good[2]]);
        assert_eq!(
            compare_names(&csharp, &unknown_twice, &redact(&unknown_twice), agents),
            Ok(4)
        );
        assert!(compare_names(&csharp, &twice, &redact(&twice), agents).is_err());
        let other_unknown = live(&[good[0], good[1], (UNKNOWN_NAME_ID, "Unknown", "User")]);
        assert!(compare_names(&csharp, &other_unknown, &redact(&other_unknown), agents).is_err());
        let missing = live(&good[..2]);
        assert!(compare_names(&csharp, &missing, &redact(&missing), agents).is_err());
    }

    fn datagram<M: Msg>(message: &M) -> Vec<u8> {
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(message, 1, true, false, &[], &mut bytes).unwrap();
        bytes
    }

    fn owner_appearance(owner: Uuid, params: &[u8]) -> AvatarAppearance {
        use ferroan_protocol::msgs::avatar_appearance::{
            AppearanceHover, ObjectData, Sender, VisualParam,
        };
        AvatarAppearance {
            sender: Sender {
                id: owner,
                is_trial: false,
            },
            object_data: ObjectData {
                texture_entry: vec![1, 2, 3, 4],
            },
            visual_param: params
                .iter()
                .map(|param_value| VisualParam {
                    param_value: *param_value,
                })
                .collect(),
            appearance_data: Vec::new(),
            appearance_hover: vec![AppearanceHover {
                hover_height: [0.0, 0.0, 0.0].into(),
            }],
            omitted_trailing_blocks: 0,
        }
    }

    fn open_circuit(owner: Uuid) -> UseCircuitCode {
        let mut message = UseCircuitCode::default();
        message.circuit_code.id = owner;
        message
    }

    fn record(kind: Kind, bytes: Vec<u8>) -> Record {
        Record {
            kind,
            time_ms: 0,
            bytes,
        }
    }

    #[test]
    fn login_circuits_must_carry_the_stored_appearance() {
        let owner = Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        let stored = crate::avatar_live::stored_visual_params();
        let default = ferroan_types::DEFAULT_VISUAL_PARAMS;
        let open = record(Kind::UdpIn, datagram(&open_circuit(owner)));
        let appear = record(Kind::UdpOut, datagram(&owner_appearance(owner, &stored)));
        let bodies = appearance_bodies(
            &[open.clone(), appear.clone(), open.clone(), appear.clone()],
            owner,
            &stored,
            2,
        )
        .unwrap();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[0], bodies[1]);

        let wrong = record(Kind::UdpOut, datagram(&owner_appearance(owner, default)));
        assert!(
            appearance_bodies(&[open.clone(), wrong], owner, &stored, 1)
                .unwrap_err()
                .contains("stored appearance")
        );

        let mut altered = owner_appearance(owner, &stored);
        altered.object_data.texture_entry = vec![9, 9, 9, 9];
        let altered = record(Kind::UdpOut, datagram(&altered));
        assert!(
            appearance_bodies(&[open.clone(), appear, open, altered], owner, &stored, 2,)
                .unwrap_err()
                .contains("differ across logins")
        );

        let early = record(Kind::UdpOut, datagram(&owner_appearance(owner, &stored)));
        assert!(
            appearance_bodies(&[early], owner, &stored, 1)
                .unwrap_err()
                .contains("before UseCircuitCode")
        );
    }

    #[test]
    fn a_capture_over_the_cap_is_refused() {
        let dir = ferroan_testkit::TempDir::new("ferroan-capture-cap");
        let path = dir.path().join("capture.cap");
        std::fs::write(&path, b"12345").unwrap();
        let error = read_limited(&path, 4).unwrap_err();
        assert!(error.contains(ferroan_diag::CAPTURE_FILE_BYTES));
    }
}
