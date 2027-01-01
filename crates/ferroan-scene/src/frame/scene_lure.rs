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
//   Source/OpenSim.Region.CoreModules/Avatar/Lure/LureModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Lure/HGLureModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The lure's arrival half (Q863, P5.110): `TeleportLureRequest` (71), which
//! the lured viewer sends on the circuit it is already on
//! (`OpenMetaverse/AgentManager.cs` 2993) and not to the region it is heading
//! for — the region that reaches it is the one that offered the lure, and its
//! own scene initiates the move, the pin's handler reading the far handle out
//! of the lure id and calling `Scene.RequestTeleportLocation` from it — from
//! the region's post through the frame's request queue to Q482c's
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
//! `Vector3.Zero` as the look-at. The circuit's decode of the packet is
//! `ferroan-client`'s `circuit.rs`, and it compares neither embedded id: the
//! pin validates a packet only `if (packet.NeedValidateIDs)`
//! (`LLUDPServer.cs` 1327-1331) and `TeleportLureRequestPacket`'s constructor
//! leaves that false (OpenMetaverse `_Packets_.cs` 10682, at the 1.2.9
//! assembly the pin references), so the post names the circuit's own agent
//! whatever the packet's `Info` block holds.
//!
//! What runs behind the post is the module's own gate, and it is the pin's:
//! `LureModule` subscribes the viewer's `OnTeleportLureRequest` only while
//! enabled (62-68, 110-115) and clears the flag and unsubscribes when no
//! message transfer module is registered (74-96), so a region that disabled
//! local lures — or that names no transfer module — decodes the packet and
//! moves nobody. [`TerrainFrame::set_lure_module`] carries the resolved pair
//! and [`Scene::lure_request`] reads it.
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
//! check is `Scene::server_teleport`'s and the packet refusals are the
//! circuit's — so nothing is added between the parse and the spec.
//!
//! The two halves of the lure are not symmetric in scope, and the asymmetry is
//! the row's: `StartLure` (70), the offer, is **not** ported here, and what
//! holds it is not the enum. `OnStartLure` (`LureModule.cs` 144-190) sends one
//! of two dialogs — `GodLikeRequestTeleport` on the god-like branch (172) and
//! `RequestTeleport` otherwise (180) — and the first is already pinned, by
//! `fixtures/instant-message/digest.json`'s `"dialogs": "0,19,25"`.
//! `RequestLure` 26 is not one `StartLure` sends at all: it is the dialog
//! `OnInstantMessage` (135-143) forwards inbound. Both of those bytes are
//! measured and not guessed, 22 and 26, from the `UtopiaSkye.OpenMetaverse`
//! 1.2.9 assembly `docs/REFERENCES.md` 14 names at .NET 10.0.14 — the runtime
//! `fixtures/instant-message/digest.json` records — and that probe answers the
//! fixture's own three dialogs as well, so the hand that gave 0, 19 and 25 gave
//! 22. What is missing is a committed line for it: `tools/instant-message-oracle`'s
//! dialog list (`Program.cs` 82-87) names three and not `RequestTeleport`, and a
//! fourth moves `digest.json`'s `dialogs` field and the digest over the
//! canonical lines, which the region's instant-message fixture test asserts —
//! Q847's fixture to extend and not this row's. That oracle does run here: its
//! gate at `Program.cs` 50-55 refuses any runtime whose description lacks
//! 10.0.14, the host's default roll-forward picks 10.0.15 and it exits 1, and
//! pinning the built `runtimeconfig.json` to 10.0.14 with `rollForward: disable`
//! gets past it and reproduces the committed `digest.json` byte for byte. It
//! reads no `libopenmetaverse` checkout either way, the enum resolving through
//! the `PackageReference` its project file carries. What the god-like branch waits
//! on is its own two flags at 168, `Scene.Permissions.IsAdministrator` and
//! `ScenePresence.IsViewerUIGod`, neither of which the frame holds: the staff
//! fold is region-side and Q852's gap 3 names the GodController row that would
//! carry `IsViewerUIGod` as absent. `docs/found/Q863.md` records the split.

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
    /// The post carries the id and not a spec, because the pin parses it on
    /// the region side and behind a gate only the frame thread can read:
    /// `LureModule.m_Enabled` is scene state, so the parse and the gate both
    /// run in `Scene::lure_request` where the frame loop does, and this is the
    /// shape [`TerrainFrame::server_teleport`] already has for the door it
    /// reaches. The spec that parse produces is [`ServerTeleport::Region`] —
    /// the same variant Q482c's far-handle forms ride, so the checks, the sink
    /// and the packets are the ones that row already proved — and `look_at` is
    /// the pin's `Vector3.Zero` (200).
    ///
    /// The answer on the far side is a [`ServerTeleportRefusal`] and the pin's
    /// handler has nowhere to put one, so it is dropped: a missing presence is
    /// the pin's silent return, and an undelivered command is reported at the
    /// seat by its own limit id (`client.server-teleport-queue`). Only the
    /// queue's own refusal is the caller's to report, and that is the
    /// [`TerrainError`] the `?` carries.
    pub fn teleport_lure_request(
        &self,
        agent: Uuid,
        lure_id: Uuid,
        flags: u32,
    ) -> Result<(), TerrainError> {
        self.request(Request::TeleportLureRequest {
            agent,
            lure_id,
            flags,
        })?;
        Ok(())
    }
}

impl Scene {
    /// `LureModule.OnTeleportLureRequest` (`LureModule.cs` 192-201) behind the
    /// module's own gate, which is the pin's and not Ferroan's: the pin only
    /// ever reaches this handler through a subscription it makes while
    /// enabled. `AddRegion` (62-63) returns before `OnNewClient += ` (68) when
    /// `m_Enabled` is false, so `OnNewClient` (110-115) never wires the
    /// viewer's `OnTeleportLureRequest` and `LLClientView`'s `?.Invoke` finds
    /// no subscriber; `RegionLoaded` (74-96) reaches the same place a second
    /// way, clearing `m_Enabled` (89) and unsubscribing (91-93) when
    /// `RequestModuleInterface<IMessageTransferModule>()` (82) answers null.
    /// Both legs are the region's config, resolved once at startup into
    /// [`TerrainFrame::set_lure_module`], and with the gate closed the packet
    /// is still decoded and still posted — as the pin decodes it and raises to
    /// nobody — but it moves no presence and touches no teleport queue. The
    /// hypergrid handler `[Messaging] LureModule = HGLureModule` selects
    /// (`HGLureModule.cs` 55-64, shipped by `GridHypergrid.ini` 81-82) is
    /// Q37e's and is not here.
    ///
    /// The three statements are `lure_teleport` above and `server_teleport`'s
    /// presence check, and the refusal is dropped for the reason
    /// `TerrainFrame::teleport_lure_request` gives.
    pub(super) fn lure_request(&self, agent: Uuid, lure_id: Uuid, flags: u32) {
        if !self.lure_module {
            return;
        }
        let _refusal = self.server_teleport(agent, lure_teleport(lure_id, flags));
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
