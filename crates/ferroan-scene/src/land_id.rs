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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Framework/Util.cs (BuildFakeParcelID, BuildFakeParcelID with
//     z, ParseFakeParcelID, BytesToUInt64Big, UIntsToLong,
//     RegionHandleToWorldLoc)
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs (GetLandObjectClippedXY)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs (UpdateGeometryValues)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The fake parcel id, the two land lookups and the region-handle arithmetic
//! the `RemoteParcelRequest` cap resolves a point with, at Pin10
//! `7dbaf74dd6`.
//!
//! `build_fake_parcel_id` packs a region handle and a metre position into the
//! sixteen bytes `Util.BuildFakeParcelID` builds (`Util.cs` 2484-2495): the
//! handle little-endian at bytes 0-7, x little-endian at 8-9, y little-endian
//! at 12-13, zeros elsewhere. `uuid::Uuid::from_bytes` renders those bytes to
//! the same string the pinned `OpenMetaverse.UUID` does — the probe in
//! `tools/parcel-id-oracle` confirms the big-endian rendering, so the cap's
//! LLSD reply matches `LLSDxmlEncode2` byte for byte.
//!
//! `uints_to_long` and `region_handle_to_world_loc` are the two handle reads
//! the cap's remote branches run (Q701c): `Util.UIntsToLong` (`Util.cs`
//! 398-401), which `GridRegion.RegionHandle` (`IGridService.cs` 496-499) is
//! over a region's two loc cells, and `Util.RegionHandleToWorldLoc` (`Util.cs`
//! 426-430), which `LandManagementModule.cs` 2235 splits a requested
//! `region_handle` with before the `GetRegionByPosition` lookup.
//!
//! `clipped_cell` is `GetLandObjectClippedXY`'s index arithmetic
//! (`LandManagementModule.cs` 985-1018): round each axis to a whole metre,
//! clamp into the region, then divide by the four-metre land unit. It is the
//! round-and-clamp form, distinct from the truncating `GetLandObject` that
//! [`crate::parcels::ParcelMap::at_metres`] follows.
//!
//! `last_cell` is the `lastX`/`lastY` walk of `LandObject.UpdateGeometryValues`
//! (`LandObject.cs` 1203-1253): the bitmap is walked x outer, y inner and the
//! last marked cell kept, which is what a parcel's `LandData.FakeID` packs.

use uuid::Uuid;

/// `Constants.LandUnit`: one land cell is four metres.
const LAND_UNIT: i32 = 4;

/// `Util.BuildFakeParcelID(ulong, uint, uint)`, `Util.cs` 2484-2495.
///
/// The region handle goes in little-endian at bytes 0-7, x little-endian at
/// bytes 8-9 and y little-endian at bytes 12-13; bytes 10-11 and 14-15 stay
/// zero. The result is the UUID whose string form the cap replies with.
pub fn build_fake_parcel_id(region_handle: u64, x: u32, y: u32) -> Uuid {
    let bytes = [
        region_handle as u8,
        (region_handle >> 8) as u8,
        (region_handle >> 16) as u8,
        (region_handle >> 24) as u8,
        (region_handle >> 32) as u8,
        (region_handle >> 40) as u8,
        (region_handle >> 48) as u8,
        (region_handle >> 56) as u8,
        x as u8,
        (x >> 8) as u8,
        0,
        0,
        y as u8,
        (y >> 8) as u8,
        0,
        0,
    ];
    Uuid::from_bytes(bytes)
}

/// `Util.BuildFakeParcelID(ulong, uint, uint, uint)`, `Util.cs` 2497-2507:
/// [`build_fake_parcel_id`] with the four-argument form, which puts z
/// little-endian at bytes 10-11 - the two the three-argument form leaves zero.
/// `LureModule.OnStartLure`
/// (`Source/OpenSim.Region.CoreModules/Avatar/Lure/LureModule.cs` 144-190 at
/// Pin10 `7dbaf74dd6`) calls it at 158-162 with the lure target's
/// `AbsolutePosition` and `Z + 2`, and the comment at 152-157 gives the reason:
/// rounding Z up rather than casting it down stops a tall avatar being handed a
/// teleport Z by a short one that drops it through or embeds it in a thin floor
/// on arrival. The cast to `uint` is the pin's, so a negative Z wraps rather
/// than saturating; the caller adds the two before casting, as 162 does.
///
/// `fixtures/parcel-id/cases.txt` carries the pin's own `fakez`, `lure` and
/// `refused` lines for this packing, printed by `tools/parcel-id-oracle` from
/// the pinned `Util.cs` and the pinned `OpenMetaverse.Utils`.
pub fn build_fake_parcel_id_z(region_handle: u64, x: u32, y: u32, z: u32) -> Uuid {
    let bytes = [
        region_handle as u8,
        (region_handle >> 8) as u8,
        (region_handle >> 16) as u8,
        (region_handle >> 24) as u8,
        (region_handle >> 32) as u8,
        (region_handle >> 40) as u8,
        (region_handle >> 48) as u8,
        (region_handle >> 56) as u8,
        x as u8,
        (x >> 8) as u8,
        z as u8,
        (z >> 8) as u8,
        y as u8,
        (y >> 8) as u8,
        0,
        0,
    ];
    Uuid::from_bytes(bytes)
}

/// `Util.BytesToUInt64Big`, `Util.cs` 2476-2481: big-endian over the first
/// eight bytes, and zero when fewer than eight arrive.
/// `LandManagementModule.cs` 2227 reads the request's `region_handle`
/// OSDBinary with it, behind the `tmp is OSDBinary` type test at 2223, so a
/// wrong-typed element never reaches the cast. The short-input rule and the
/// first-eight-bytes rule are recorded by `tools/parcel-id-oracle` in
/// `fixtures/parcel-id/cases.txt` ("b2u" lines), and are not this port's
/// reading of them alone.
pub fn bytes_to_u64_big(bytes: &[u8]) -> u64 {
    if bytes.len() < 8 {
        return 0;
    }
    ((bytes[0] as u64) << 56)
        | ((bytes[1] as u64) << 48)
        | ((bytes[2] as u64) << 40)
        | ((bytes[3] as u64) << 32)
        | ((bytes[4] as u64) << 24)
        | ((bytes[5] as u64) << 16)
        | ((bytes[6] as u64) << 8)
        | (bytes[7] as u64)
}

/// `Util.UIntsToLong(uint, uint)`, `Util.cs` 398-401: the high word over the
/// low. `GridRegion.RegionHandle` (`IGridService.cs` 496-499) is this over a
/// region's two loc cells, so the handle a cap remote branch packs is computed
/// from the grid reply's `locX`/`locY` and is not itself a reply field. The
/// oracle's `l2h` lines record the packing, transposed pairs included, so a
/// packer that swaps the cells differs.
pub fn uints_to_long(x: u32, y: u32) -> u64 {
    ((x as u64) << 32) | (y as u64)
}

/// `Util.RegionHandleToWorldLoc(ulong, out uint, out uint)`, `Util.cs`
/// 426-430: the handle's high half is the world X, the low half the world Y.
/// `LandManagementModule.cs` 2235 splits the requested `region_handle` with it
/// before the `GetRegionByPosition` lookup at 2236. The oracle's `r2w` lines
/// record the split for the fixture handles, so a swapped or little-endian
/// reader differs on every one.
pub fn region_handle_to_world_loc(handle: u64) -> (u32, u32) {
    ((handle >> 32) as u32, (handle & 0xffff_ffff) as u32)
}

/// `Util.ParseFakeParcelID`, `Util.cs` 2509-2519: the inverse read of
/// [`build_fake_parcel_id`]. The handle comes back little-endian from bytes
/// 0-7 (`Utils.BytesToUInt64`), x from the little-endian pair at 8-9 and y
/// from the pair at 12-13, each masked to sixteen bits. The id counts as a
/// fake one only when bytes 0 and 4 are zero (the world location's low bytes,
/// a multiple of 256 the packing leaves there), x and y are below 16384
/// (bytes 9 and 13 below 64) and bytes 14-15 are zero; every other id fails
/// the validation, which the comment at 2517 says only reduces the odds of
/// reading a real UUID as an encoded parcel.
///
/// `ClientOnParcelInfoRequest` (`LandManagementModule.cs` 2308) reads a
/// viewer's `ParcelInfoRequest` with it, and `GetLandObjectByfakeID` (949-952)
/// reads the same id again for the clipped fallback.
pub fn parse_fake_parcel_id(id: Uuid) -> Option<(u64, u32, u32)> {
    let bytes = id.as_bytes();
    let region_handle = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
    let x = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
    let y = u16::from_le_bytes([bytes[12], bytes[13]]) as u32;
    // bytes[0] == 0 && bytes[4] == 0 && bytes[9] < 64 && bytes[13] < 64 &&
    // bytes[14] == 0 && bytes[15] == 0. The x/y masks at 2513-2514 are the
    // sixteen-bit pairs already read, so the `& 0xffff` never narrows.
    if bytes[0] != 0 || bytes[4] != 0 || bytes[9] >= 64 || bytes[13] >= 64 {
        return None;
    }
    if bytes[14] != 0 || bytes[15] != 0 {
        return None;
    }
    Some((region_handle, x, y))
}

/// `Util.ParseFakeParcelID(UUID, out ulong, out uint, out uint, out uint)`,
/// `Util.cs` 2521-2528: the **non-validating** overload, and the one the lure
/// reads with. `LureModule.OnTeleportLureRequest`
/// (`Source/OpenSim.Region.CoreModules/Avatar/Lure/LureModule.cs` 192-201 at
/// Pin10 `7dbaf74dd6`) calls it at 197 on the `LureID` a viewer's
/// `TeleportLureRequest` carries and hands the three coordinates straight to
/// `Scene.RequestTeleportLocation` at 200.
///
/// Unlike [`parse_fake_parcel_id` it has no validation at all — no `bytes[0]`,
/// `bytes[4]`, `bytes[9]`, `bytes[13]`, `bytes[14]` or `bytes[15]` test and no
/// `false` to return — so any UUID parses, a real one included, and the caller
/// learns nothing from the read. That is the pin's shape and not an omission
/// here: the destination a bogus id names is refused further down, by
/// `EntityTransferModule.Teleport`'s own handle checks, which answer
/// `SendTeleportFailed` rather than a parse error. The three reads are the
/// pinned `OpenMetaverse.Utils` ones — little-endian `BytesToUInt64` over bytes
/// 0-7 and `BytesToUInt(bytes, 8)` / `(bytes, 12)` masked to sixteen bits — and
/// z is the **high** half of the word at offset 8, bytes 10-11, which is
/// [`build_fake_parcel_id_z`]'s z slot and not x's.
///
/// `fixtures/parcel-id/cases.txt` carries the pin's own `lure` and `refused`
/// lines: nine round trips over `handles[0]` and the four ids the validating
/// overload refuses, each read back with this one and printed beside
/// `validating=` so the two overloads are witnessed apart. The x = 20000 row is
/// the one that matters — it puts 78 in bytes[9] against the `< 64` test, so
/// the validating read answers false while this one answers 20000.
pub fn parse_fake_parcel_id_with_z(id: Uuid) -> (u64, u32, u32, u32) {
    let bytes = id.as_bytes();
    let region_handle = u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]);
    let x = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
    let z = u16::from_le_bytes([bytes[10], bytes[11]]) as u32;
    let y = u16::from_le_bytes([bytes[12], bytes[13]]) as u32;
    (region_handle, x, y, z)
}

/// `GetLandObjectClippedXY`'s cell arithmetic, `LandManagementModule.cs`
/// 985-1018. `(int)MathF.Round(x)` rounds half to even; the cap reaches this
/// with whole-metre values (it casts the LLSD real to `uint` first), so the
/// tie mode is not exercised there, but it is kept faithful here.
///
/// `size_x` and `size_y` are the region's extent in metres. The result is the
/// four-metre cell index, clamped into `0..size/4 - 1`; the caller's own
/// bounds check answers nothing for an empty cell, as the C# `try`/`catch`
/// around `m_landList[m_landIDList[avx, avy]]` does.
pub fn clipped_cell(x: f32, y: f32, size_x: i32, size_y: i32) -> (usize, usize) {
    let mut avx = x.round_ties_even() as i32;
    if avx < 0 {
        avx = 0;
    } else {
        if avx >= size_x {
            avx = size_x - 1;
        }
        avx /= LAND_UNIT;
    }

    let mut avy = y.round_ties_even() as i32;
    if avy < 0 {
        avy = 0;
    } else {
        if avy >= size_y {
            avy = size_y - 1;
        }
        avy /= LAND_UNIT;
    }

    (avx as usize, avy as usize)
}

/// The `lastX`/`lastY` a parcel's `LandData.FakeID` packs, from
/// `LandObject.UpdateGeometryValues` (`LandObject.cs` 1203-1253): the cells
/// are walked x outer, y inner and the last marked cell is kept. `cells` is
/// the region's flat `y * width + x` map, `height` its cell rows.
///
/// Crate-private, because the walk reads `width * height` cells and no caller
/// outside this crate may supply those dimensions. Its one caller,
/// `ParcelMap::parcel_fake_id`, passes the width and the height of the same map
/// it hands over as `cells`, and `ParcelMap::empty` — the only constructor —
/// checks each region side with `height::check_edge`: 16 to 4096 metres in
/// steps of 16, the `terrain.edge` row of `docs/LIMITS.md`, reported through
/// ferroan-diag when refused. The walk therefore reads at most 1024 × 1024
/// cells, a bound the region's own extent already carries, so this adds no
/// limit id of its own.
///
/// Returns nothing when no cell carries `local_id`, which a parcel reached by
/// a lookup never is.
pub(crate) fn last_cell(
    cells: &[u32],
    width: usize,
    height: usize,
    local_id: i32,
) -> Option<(usize, usize)> {
    let id = u32::try_from(local_id).ok()?;
    let mut last: Option<(usize, usize)> = None;
    for x in 0..width {
        for y in 0..height {
            if cells[y * width + x] == id {
                last = Some((x, y));
            }
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    // Values printed by tools/parcel-id-oracle (UtopiaSkye.OpenMetaverse 1.2.9,
    // the version Directory.Build.props pins) at runtime 10.0.15. The handle
    // 281474976776192 is 0x0001000000010000, (256*256 << 32) | (256*256).
    #[test]
    fn fake_ids_match_the_pinned_uuid() {
        assert_eq!(
            build_fake_parcel_id(281474976776192, 4, 8).to_string(),
            "00000100-0000-0100-0400-000008000000"
        );
        // 1099511628032256 is (1000*256 << 32) | (1001*256) = 0x0003E8000003E900.
        assert_eq!(
            build_fake_parcel_id(1099511628032256, 4, 8).to_string(),
            "00e90300-00e8-0300-0400-000008000000"
        );
        // x = 256 carries into the next byte pair (0x0100).
        assert_eq!(
            build_fake_parcel_id(281474976776192, 256, 0).to_string(),
            "00000100-0000-0100-0001-000000000000"
        );
        // The extent walk packs lastX * 4, lastY * 4.
        assert_eq!(
            build_fake_parcel_id(281474976776192, 12, 0).to_string(),
            "00000100-0000-0100-0c00-000000000000"
        );
        assert_eq!(
            Uuid::nil().to_string(),
            "00000000-0000-0000-0000-000000000000"
        );
    }

    #[test]
    fn fake_id_bytes_are_the_pinned_packing() {
        // Util.cs 2486-2492: handle LE 0-7, x LE 8-9, y LE 12-13, zeros else.
        let id = build_fake_parcel_id(0x0001000000010000, 0x0408, 0x0204);
        assert_eq!(
            id.as_bytes(),
            &[
                0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x08, 0x04, 0, 0, 0x04, 0x02, 0, 0,
            ]
        );
    }

    #[test]
    fn clipped_cells_match_the_probe() {
        // 256 m region, 64 x 64 cells. tools/parcel-id-oracle "clip" lines.
        assert_eq!(clipped_cell(0.0, 0.0, 256, 256), (0, 0));
        assert_eq!(clipped_cell(255.0, 255.0, 256, 256), (63, 63));
        assert_eq!(clipped_cell(256.0, 256.0, 256, 256), (63, 63));
        assert_eq!(clipped_cell(300.0, 5.0, 256, 256), (63, 1));
        assert_eq!(clipped_cell(-1.0, 7.0, 256, 256), (0, 1));
        assert_eq!(clipped_cell(127.0, 129.0, 256, 256), (31, 32));
        assert_eq!(clipped_cell(128.0, 128.0, 256, 256), (32, 32));
    }

    /// `Util.BytesToUInt64Big`, `Util.cs` 2476-2481, as
    /// `tools/parcel-id-oracle` records it. Every case below is one of the
    /// oracle's `b2u` lines in `fixtures/parcel-id/cases.txt`, printed by the
    /// transcription of the pin in that tool and not computed here, so the
    /// short-input rule and the first-eight-bytes rule are the recorded ones.
    /// The three handles read back from their own big-endian eight bytes and
    /// none is byte-palindromic, so a little-endian reader differs on all
    /// three; a 0- and a 7-byte OSDBinary answer 0, so a reader that
    /// zero-pads on either side differs on both; and the two 11-byte inputs
    /// answer from their first eight bytes, so a reader that takes the last
    /// eight or the whole array differs on both.
    #[test]
    fn bytes_to_u64_big_matches_the_pin() {
        // b2u handle=281474976776192 len=8 bytes=0001000000010000
        // value=281474976776192. The oracle records this input twice, once as
        // the round trip of the first handle and once in the length sweep
        // below (`b2u len=8 bytes=0001000000010000 value=281474976776192`);
        // the two lines agree, so one assertion stands for both.
        assert_eq!(
            bytes_to_u64_big(&[0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00]),
            281_474_976_776_192
        );
        // b2u handle=1099511628032256 len=8 bytes=0003e8000003e900
        // value=1099511628032256
        assert_eq!(
            bytes_to_u64_big(&[0x00, 0x03, 0xE8, 0x00, 0x00, 0x03, 0xE9, 0x00]),
            1_099_511_628_032_256
        );
        // b2u handle=1125899907104768 len=8 bytes=0004000000040000
        // value=1125899907104768
        assert_eq!(
            bytes_to_u64_big(&[0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00]),
            1_125_899_907_104_768
        );
        // b2u len=0 bytes= value=0
        assert_eq!(bytes_to_u64_big(&[]), 0);
        // b2u len=7 bytes=01020304050607 value=0
        assert_eq!(bytes_to_u64_big(&[1, 2, 3, 4, 5, 6, 7]), 0);
        // b2u len=11 bytes=ffffffffffffffffaabbcc value=18446744073709551615
        let mut eleven = [0u8; 11];
        eleven[..8].fill(0xFF);
        eleven[8..].copy_from_slice(&[0xAA, 0xBB, 0xCC]);
        assert_eq!(bytes_to_u64_big(&eleven), u64::MAX);
        // b2u len=11 bytes=0102030405060708090a0b value=72623859790382856
        assert_eq!(
            bytes_to_u64_big(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0x0A, 0x0B]),
            72_623_859_790_382_856
        );
    }

    /// `Util.RegionHandleToWorldLoc` and `Util.UIntsToLong`, `Util.cs`
    /// 426-430 and 398-401, as `tools/parcel-id-oracle` records them: the
    /// `r2w` and `l2h` lines of `fixtures/parcel-id/cases.txt` (Q701c),
    /// printed by the transcription of the pin in that tool and not computed
    /// here. Each fixture handle splits into its own world coordinates and the
    /// three handles are not half-palindromic, so a swapped-halves or
    /// little-endian reader differs on all three; the transposed `l2h` pair
    /// packs into different handles, so a packer that swaps the loc cells
    /// differs on both.
    #[test]
    fn handle_world_loc_and_packing_match_the_pin() {
        // r2w handle=281474976776192 x=65536 y=65536
        assert_eq!(region_handle_to_world_loc(281474976776192), (65536, 65536));
        // r2w handle=1099511628032256 x=256000 y=256256
        assert_eq!(
            region_handle_to_world_loc(1099511628032256),
            (256000, 256256)
        );
        // r2w handle=1125899907104768 x=262144 y=262144
        assert_eq!(
            region_handle_to_world_loc(1125899907104768),
            (262144, 262144)
        );

        // l2h locX=512 locY=256 handle=2199023255808, and the transpose
        // l2h locX=256 locY=512 handle=1099511628288.
        assert_eq!(uints_to_long(512, 256), 2199023255808);
        assert_eq!(uints_to_long(256, 512), 1099511628288);
        // The three fixture handles pack back from their own loc cells.
        assert_eq!(uints_to_long(65536, 65536), 281474976776192);
        assert_eq!(uints_to_long(256000, 256256), 1099511628032256);
        assert_eq!(uints_to_long(262144, 262144), 1125899907104768);

        // The two reads are inverses on every fixture handle: the world
        // split packs back to the handle it came from.
        for handle in [281474976776192u64, 1099511628032256, 1125899907104768] {
            let (x, y) = region_handle_to_world_loc(handle);
            assert_eq!(uints_to_long(x, y), handle);
        }
    }

    #[test]
    fn last_cell_keeps_the_final_marked_cell() {
        // tools/parcel-id-oracle "extent": a 4x4 walk with cells
        // (1,1)(1,2)(1,3)(2,1)(2,2)(2,3)(3,0) marked ends at (3, 0).
        let mut cells = [0u32; 16];
        for i in [3, 5, 6, 9, 10, 13, 14] {
            cells[i] = 1;
        }
        assert_eq!(last_cell(&cells, 4, 4, 1), Some((3, 0)));
        // A plain 2x2 rectangle ends at its last cell (1, 1).
        assert_eq!(last_cell(&[1, 1, 1, 1], 2, 2, 1), Some((1, 1)));
        // No cell carries the id.
        assert_eq!(last_cell(&[0; 16], 4, 4, 1), None);
        assert_eq!(last_cell(&[1; 16], 4, 4, 7), None);
    }

    /// `Util.BuildFakeParcelID(ulong, uint, uint, uint)`, `Util.cs` 2497-2507,
    /// as `tools/parcel-id-oracle` records it in the eighteen `fakez` lines of
    /// `fixtures/parcel-id/cases.txt`. Every byte string below is copied from
    /// one of those lines and not computed here: the tool transcribes the pin's
    /// packing and lets the pinned `OpenMetaverse.UUID` render it. The three
    /// handles are the fixture's three and x and y are 4 and 8 throughout, so
    /// the only field moving is z, over 0, 2, 8, 255, 256 and 300 — 256 and 300
    /// past a byte mask and 300 not a power of two, so a port that masks z to a
    /// byte or swaps the two halves of the word differs.
    #[test]
    fn the_four_argument_build_puts_z_at_bytes_ten_and_eleven() {
        let cases: &[(u64, u32, [u8; 16])] = &[
            (
                281474976776192,
                0,
                [
                    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0x00, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                281474976776192,
                2,
                [
                    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0x02, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                281474976776192,
                8,
                [
                    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0x08, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                281474976776192,
                255,
                [
                    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0xff, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                281474976776192,
                256,
                [
                    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0x00, 0x01, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                281474976776192,
                300,
                [
                    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0x2c, 0x01, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1099511628032256,
                0,
                [
                    0x00, 0xe9, 0x03, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x04, 0x00, 0x00, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1099511628032256,
                2,
                [
                    0x00, 0xe9, 0x03, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x04, 0x00, 0x02, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1099511628032256,
                8,
                [
                    0x00, 0xe9, 0x03, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x04, 0x00, 0x08, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1099511628032256,
                255,
                [
                    0x00, 0xe9, 0x03, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x04, 0x00, 0xff, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1099511628032256,
                256,
                [
                    0x00, 0xe9, 0x03, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x04, 0x00, 0x00, 0x01, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1099511628032256,
                300,
                [
                    0x00, 0xe9, 0x03, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x04, 0x00, 0x2c, 0x01, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1125899907104768,
                0,
                [
                    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x00, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1125899907104768,
                2,
                [
                    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x02, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1125899907104768,
                8,
                [
                    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x08, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1125899907104768,
                255,
                [
                    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0xff, 0x00, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1125899907104768,
                256,
                [
                    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x00, 0x01, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
            (
                1125899907104768,
                300,
                [
                    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x2c, 0x01, 0x08,
                    0x00, 0x00, 0x00,
                ],
            ),
        ];
        for &(handle, z, bytes) in cases {
            assert_eq!(
                build_fake_parcel_id_z(handle, 4, 8, z).as_bytes(),
                &bytes,
                "handle = {handle}, z = {z}"
            );
            // The three-argument form leaves the same two bytes zero, so a port
            // that reached for it and dropped the height differs on every row
            // but z = 0.
            if z != 0 {
                assert_ne!(
                    build_fake_parcel_id_z(handle, 4, 8, z),
                    build_fake_parcel_id(handle, 4, 8)
                );
            }
        }
    }

    /// `Util.ParseFakeParcelID(UUID, out ulong, out uint, out uint, out uint)`,
    /// `Util.cs` 2521-2528, as the `lure` lines of
    /// `fixtures/parcel-id/cases.txt` record it: nine round trips over the
    /// fixture's first handle, each built with the four-argument overload above
    /// and read back with this one. x, y and z are kept apart in every row but
    /// the first, so a read that answered x for z — which is what taking the
    /// low half of the word at offset 8 gives — differs on eight of the nine.
    #[test]
    fn the_lure_read_recovers_the_three_coordinates() {
        const HANDLE: u64 = 281474976776192;
        let cases: &[(u32, u32, u32)] = &[
            (4, 8, 2),
            (2, 8, 4),
            (4, 2, 8),
            (8, 4, 2),
            (0, 0, 0),
            (255, 255, 257),
            (300, 8, 2),
            (4, 300, 2),
            (20000, 8, 2),
        ];
        for &(x, y, z) in cases {
            let id = build_fake_parcel_id_z(HANDLE, x, y, z);
            assert_eq!(
                parse_fake_parcel_id_with_z(id),
                (HANDLE, x, y, z),
                "x = {x}, y = {y}, z = {z}"
            );
        }
    }

    /// The two overloads witnessed apart, over the `refused` lines of
    /// `fixtures/parcel-id/cases.txt`: each id fails the validating read at
    /// `Util.cs` 2509-2519 and still parses at 2521-2528, which is the
    /// difference `LureModule.OnTeleportLureRequest` depends on — it reads with
    /// the non-validating one, so a lure id the cap would refuse still names a
    /// destination here. The four ids are the fixture's: bytes[0] set, bytes[4]
    /// set, bytes[14] set, and x = 20000 putting 78 in bytes[9] against the
    /// `< 64` test.
    #[test]
    fn the_lure_read_accepts_what_the_validating_read_refuses() {
        const HANDLE: u64 = 281474976776192;
        let base = build_fake_parcel_id_z(HANDLE, 4, 8, 2);
        let flip = |index: usize, value: u8| {
            let mut bytes = *base.as_bytes();
            bytes[index] = value;
            Uuid::from_bytes(bytes)
        };
        let cases: &[(Uuid, u64, u32, u32, u32)] = &[
            (flip(0, 1), 281474976776193, 4, 8, 2),
            (flip(4, 2), 281483566710784, 4, 8, 2),
            (flip(14, 1), HANDLE, 4, 8, 2),
            (
                build_fake_parcel_id_z(HANDLE, 20000, 8, 2),
                HANDLE,
                20000,
                8,
                2,
            ),
        ];
        for &(id, handle, x, y, z) in cases {
            // The validating read refuses every one of them.
            assert!(parse_fake_parcel_id(id).is_none(), "{id}");
            assert_eq!(parse_fake_parcel_id_with_z(id), (handle, x, y, z));
        }
    }
}
