// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The lure's arrival half (Q863, P5.110): `TeleportLureRequest` (71), the
//! packet the lured viewer sends to the region it is heading for, from the
//! region's post through the frame's request queue to Q482c's
//! server-initiated-teleport door.
//!
//! This file exists while `frame.rs` is being split (Q795c): the row's new
//! frame method lands here and `frame.rs` carries only the `mod` line, per the
//! busy-file rule, the way [`super::scene_grab`] does for Q837's. The pin's
//! handler is `LureModule.OnTeleportLureRequest`
//! (`Source/OpenSim.Region.CoreModules/Avatar/Lure/LureModule.cs` 192-201 at
//! Pin10 `7dbaf74dd6`), and it is three statements: parse the lure id with
//! `Util.ParseFakeParcelID`, build a `Vector3` from the three coordinates it
//! answers, and call `Scene.RequestTeleportLocation` with the far-handle
//! overload (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 5430-5451) and
//! `Vector3.Zero` as the look-at. The circuit's decode of the packet and its
//! session check are `ferroan-client`'s `circuit.rs`.
//!
//! The parse is the **non-validating** five-argument overload
//! (`Source/OpenSim.Framework/Util.cs` 2521-2528), ported as
//! [`crate::land_id::parse_fake_parcel_id_with_z`] beside the four-argument
//! `BuildFakeParcelID` (2497-2507) the luring region packs the lure target's
//! position with. It validates nothing, so a lure id that is not a fake parcel
//! id parses anyway and the handle it names is whatever bytes 0-7 held. That is
//! the pin's shape and not a gap here: `Scene.RequestTeleportLocation` refuses
//! a null or deleted presence with a silent return (5439-5441) and passes a
//! bogus handle to `EntityTransferModule.Teleport`, whose own handle checks
//! answer `SendTeleportFailed`. Ferroan holds the same two legs — the presence
//! check is [`TerrainFrame::server_teleport`]'s and the packet refusals are the
//! circuit's — so nothing is added between the parse and the spec.
//!
//! The two halves of the lure are not symmetric in scope, and the asymmetry is
//! the row's: `StartLure` (70), the offer, is **not** ported here. It needs the
//! `InstantMessageDialog` byte values for `RequestTeleport`,
//! `GodLikeRequestTeleport` and `RequestLure`, which no oracle on this host can
//! witness (`tools/instant-message-oracle` reads a `libopenmetaverse` checkout
//! the reference root does not carry, as [docs/found/Q847.md] records), and its
//! god-like branch reads `Scene.Permissions.IsAdministrator` and
//! `ScenePresence.IsViewerUIGod`, neither of which the frame holds — the staff
//! fold is region-side and Q852's gap 3 names the GodController row that would
//! carry it as absent. `docs/found/Q863.md` records both.

use super::*;

/// The three statements `LureModule.OnTeleportLureRequest` 197-200 runs, as the
/// spec Q482c's door takes: parse the lure id, make the position of its three
/// coordinates, and carry the caller's teleport flags with `Vector3.Zero` as
/// the look-at (200). Split out of the method below so the conversion is
/// witnessed without standing up a frame, and because it is the whole of what
/// this row adds over that door.
fn lure_teleport(lure_id: Uuid, flags: u32) -> ServerTeleport {
    let (handle, x, y, z) = crate::land_id::parse_fake_parcel_id_with_z(lure_id);
    ServerTeleport::Region {
        handle,
        position: [x as f32, y as f32, z as f32],
        look_at: [0.0; 3],
        flags,
    }
}

impl TerrainFrame {
    /// `TeleportLureRequest` (71, Q863): the region's post, carrying the lure
    /// id the viewer's packet named and its teleport flags. One request slot
    /// and no answer to the caller; a full queue refuses it, as the frame's
    /// other posts do.
    ///
    /// The lure id is parsed here rather than in the circuit because the pin
    /// parses it on the region side, and the spec it becomes is
    /// [`ServerTeleport::Region`] — the same variant Q482c's far-handle forms
    /// ride, so the checks, the sink and the packets are the ones that row
    /// already proved. `look_at` is the pin's `Vector3.Zero` (200).
    ///
    /// The answer is a [`ServerTeleportRefusal`] and the pin's handler has
    /// nowhere to put one, so it is dropped: a missing presence is the pin's
    /// silent return, and an undelivered command is reported at the seat by
    /// its own limit id (`client.server-teleport-queue`). Only the queue's own
    /// refusal is the caller's to report, and that is the [`TerrainError`] the
    /// `?` carries.
    pub fn teleport_lure_request(
        &self,
        agent: Uuid,
        lure_id: Uuid,
        flags: u32,
    ) -> Result<(), TerrainError> {
        let _refusal = self.server_teleport(agent, lure_teleport(lure_id, flags))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four-argument build and the five-argument read are inverses on the
    /// ids `tools/parcel-id-oracle` records, so the spec a lure names carries
    /// the handle, the three coordinates and the flags the luring region packed
    /// — which is what `LureModule.OnTeleportLureRequest` 197-200 hands
    /// `Scene.RequestTeleportLocation`. Every row below is a `lure` line of
    /// `fixtures/parcel-id/cases.txt`, over the fixture's first region handle,
    /// and x, y and z are kept apart in each so a read that answered one for
    /// another differs.
    #[test]
    fn a_lure_id_becomes_the_region_spec_the_pin_names() {
        const HANDLE: u64 = 281474976776192;
        for (x, y, z) in [
            (4u32, 8u32, 2u32),
            (2, 8, 4),
            (4, 2, 8),
            (8, 4, 2),
            (0, 0, 0),
            (255, 255, 257),
            (300, 8, 2),
            (4, 300, 2),
            (20000, 8, 2),
        ] {
            let id = crate::land_id::build_fake_parcel_id_z(HANDLE, x, y, z);
            assert_eq!(
                lure_teleport(id, 0x0000_020a),
                ServerTeleport::Region {
                    handle: HANDLE,
                    position: [x as f32, y as f32, z as f32],
                    look_at: [0.0; 3],
                    flags: 0x0000_020a,
                },
                "x = {x}, y = {y}, z = {z}"
            );
        }
    }

    /// The read validates nothing, so an id that is not a fake parcel id still
    /// names a destination and any refusal is deeper — the pin's
    /// `EntityTransferModule.Teleport` handle checks answering
    /// `SendTeleportFailed`, and Ferroan's own circuit. The id here is the
    /// fixture's first `refused` line: `BuildFakeParcelID` over the same handle
    /// with bytes[0] set to 1, which the validating read at `Util.cs`
    /// 2509-2519 refuses and the lure's read at 2521-2528 does not.
    #[test]
    fn a_lure_id_that_is_not_a_fake_parcel_id_still_names_a_destination() {
        let id = Uuid::parse_str("01000100-0000-0100-0400-020008000000").unwrap();
        assert_eq!(
            lure_teleport(id, 0),
            ServerTeleport::Region {
                handle: 281474976776193,
                position: [4.0, 8.0, 2.0],
                look_at: [0.0; 3],
                flags: 0,
            }
        );
    }
}
