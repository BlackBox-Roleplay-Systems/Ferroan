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
    AvatarAppearance, CoarseLocationUpdate, KillObject, ObjectUpdate, UUIDNameReply, UseCircuitCode,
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

/// Ferroan's minimap lists against C#'s. Each run sends one list to each
/// viewer every 50 frames, so the count follows the clock and is not
/// compared; the kinds of list are: both avatars to each viewer, and the
/// owner alone after the second bot leaves. A list to a viewer whose avatar
/// has not arrived yet (`You` -1: the owner alone to the second bot, when a
/// 50-frame boundary falls between its UseCircuitCode and its arrival, or
/// an empty list when nobody is root) is allowed on either side. Redaction puts the
/// agent placeholder in every `AgentID`, so the redacted lists are compared
/// with the fixture, and the order (the owner first, as it arrived first) is
/// checked on the raw run.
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
    let both = |seen: &[Seen<CoarseLocationUpdate>]| -> Vec<CoarseLocationUpdate> {
        seen.iter()
            .map(|seen| seen.message.clone())
            .filter(|message| message.agent_data.len() == 2 && message.location.len() == 2)
            .collect()
    };
    for (side, lists) in [("C#", both(csharp)), ("Ferroan", both(ferroan))] {
        let last = lists
            .last()
            .ok_or(format!("{side} sent no minimap list with both avatars"))?;
        for list in &lists {
            if list.location.iter().any(|location| location.y != 128) {
                return Err(format!("a {side} minimap dot left row 128"));
            }
            if !(127..=128).contains(&list.location[0].x) {
                return Err(format!("{side} moved the owner's minimap dot"));
            }
        }
        if last.location[1].x < 130 {
            return Err(format!(
                "{side}'s last minimap list has the walker at cell {}, not two cells east of 128",
                last.location[1].x
            ));
        }
    }
    Ok(format!(
        "minimap bytes: {} CoarseLocationUpdate, unreliable and unencoded, carry the agents, You and Prey of the C# capture; every dot is on row 128 and the walker ends two or more cells east; known differences: Z (0 here, 6 in C#: the home store has no terrain row), the owner's X (127 in C#: the newcomer's capsule, stacked by the landing ray cast, pushes it 2 cm west), the walker's last cell (where the walk stops) and the number of lists (one every 50 frames)",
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
/// horizontal instead is this scenario's own minimap compare, which requires the
/// owner's dot at X 127 or 128 and the walker's last cell at least two east of
/// 128. Its row-128 requirement is the one field a settle can break: the spawn's
/// Y is a cell edge and `LLClientView.cs` 4866 truncates the byte, so an avatar
/// that settles below sends 127 where the pin's capsule sends 128. That
/// requirement is exact and was not widened.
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
    Ok(format!(
        "{minimap}\navatar bytes: {} full ObjectUpdate, {} AvatarAppearance and {} KillObject match the C# capture with local ids masked, and {names} UUIDNameReply (each bot's name, and the unknown id's cached miss) match fixtures/avatars/names.cap byte for byte; the collision plane, the avatar's position and the region's time dilation are folded (plane: {} measured in this run, every one of them the pin's Vector4.UnitW or a support its MaxSlopeAngle admits with the avatar's own position on the positive side; position: the fixture and a fresh C# run at the pin both carry X and Y 128.0 exactly on all five blocks while this run's characters settle to within a millimetre of the spawn on whichever side their own contact leaves them, that settle not repeating from run to run, and absolute Z comes from the home store's missing terrain row and relative Z from C#'s landing ray cast stacking the newcomer on the other avatar; time dilation: the Jolt window's ratio follows heartbeat timing); known differences: C# can also send the kill to the leaving viewer after its LogoutReply (TB87, racing the circuit close; {} kill(s) in the C# capture), and neither the collision plane's nor the settled position's own bytes are comparable - the shipped C# region reads ubODE (RegionServerDefaults.ini 313) and this {} run reads {}, so the two take a different engine's lowest CharacterFeet contact (ScenePresence.cs 5726-5739) and its own OffsetPosition (LLClientView.cs 7049), the digits and the last millimetre of the settle differing while the rule holds; AvatarAnimation is compared by the animations scenario",
        ferroan.fulls.len(),
        ferroan.appearances.len(),
        kills.len(),
        measured_planes,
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

    /// The compare fails when a list carries the wrong `You`, a reliable
    /// header, or a Z-scaled dot off its row.
    #[test]
    fn the_minimap_compare_catches_a_wrong_index_header_or_row() {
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
        let mut off_row = found
            .coarse
            .iter()
            .map(|seen| Seen {
                flags: seen.flags,
                message: seen.message.clone(),
            })
            .collect::<Vec<_>>();
        off_row[2].message.location[1].y = 129;
        assert!(compare_coarse(&found.coarse, &off_row, &[], (&[], &[]), owner, chat).is_err());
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
