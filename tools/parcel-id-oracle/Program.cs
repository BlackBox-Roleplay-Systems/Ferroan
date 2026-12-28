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
// Ground truth for Q701a (P5.11a) and Q701c (P5.11c), the cap parcel_id
// resolution and its two remote branches.
//
// The byte packing, the clipped-lookup arithmetic, the lastX/lastY extent walk,
// the region_handle read and the remote-branch arithmetic are copied verbatim
// from the pin below; the UUID rendering and the LLSD XML reply come from the
// real UtopiaSkye.OpenMetaverse 1.2.9 assemblies the pin references, so the
// recorded bytes are the pinned ones and not a Ferroan round trip. The Rust
// ports assert these values in crates/ferroan-scene/src/land_id.rs and
// crates/ferroan-region/src/parcel_id.rs.
//
//   pin (arithmetic copied from)
//     OpenSim.Framework/Util.cs                BuildFakeParcelID        2484-2495
//     OpenSim.Framework/Util.cs                BuildFakeParcelID (z)    2497-2507
//     OpenSim.Framework/Util.cs                ParseFakeParcelID (5)    2521-2528
//     OpenSim.Framework/Util.cs                BytesToUInt64Big         2476-2481
//     OpenSim.Framework/Util.cs                UIntsToLong              398-401
//     OpenSim.Framework/Util.cs                RegionHandleToWorldLoc   426-430
//     OpenSim.Region.CoreModules/World/Land/
//         LandManagementModule.cs              GetLandObjectClippedXY   985-1018
//         LandManagementModule.cs              RemoteParcelRequest      2212-2292
//         (the remote branches                 2233-2258, 2268-2274)
//     OpenSim.Region.CoreModules/World/Land/
//         LandObject.cs                        UpdateGeometryValues     1203-1253
//     OpenSim.Services.Interfaces/IGridService.cs  GridRegion fields and the
//         RegionHandle property                229-248, 496-499
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The two `WithZ` overloads below were added by Q863 for the lure's arrival;
// the rest of the file predates it and is covered by the same notice.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT
//
// usage: ParcelIdOracle generate|verify <directory>

using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenMetaverse.StructuredData;

const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

if (args.Length != 2 || (args[0] != "generate" && args[0] != "verify"))
{
    Console.Error.WriteLine("usage: ParcelIdOracle generate|verify <directory>");
    return 2;
}

string action = args[0];
string directory = Path.GetFullPath(args[1]);

// Verbatim from OpenSim.Framework/Util.cs BuildFakeParcelID(ulong, uint, uint),
// 2484-2495. The 16-byte array is the pin's; UUID renders it below.
static UUID BuildFakeParcelID(ulong regionHandle, uint x, uint y)
{
    byte[] bytes =
    {
        (byte)regionHandle, (byte)(regionHandle >> 8), (byte)(regionHandle >> 16), (byte)(regionHandle >> 24),
        (byte)(regionHandle >> 32), (byte)(regionHandle >> 40), (byte)(regionHandle >> 48), (byte)(regionHandle >> 56),
        (byte)x, (byte)(x >> 8), 0, 0,
        (byte)y, (byte)(y >> 8), 0, 0
    };
    return new UUID(bytes, 0);
}

// Verbatim from OpenSim.Framework/Util.cs BuildFakeParcelID(ulong, uint, uint,
// uint), 2497-2507: the four-argument form LureModule.OnStartLure 144-190
// calls, with the target presence's Z + 2 in bytes 10-11 little-endian where
// the three-argument form leaves them zero. The comment at LureModule.cs
// 152-157 is why: rounding Z up rather than casting down stops a tall avatar
// arriving inside a thin floor.
static UUID BuildFakeParcelIDWithZ(ulong regionHandle, uint x, uint y, uint z)
{
    byte[] bytes =
    {
        (byte)regionHandle, (byte)(regionHandle >> 8), (byte)(regionHandle >> 16), (byte)(regionHandle >> 24),
        (byte)(regionHandle >> 32), (byte)(regionHandle >> 40), (byte)(regionHandle >> 48), (byte)(regionHandle >> 56),
        (byte)x, (byte)(x >> 8), (byte)z, (byte)(z >> 8),
        (byte)y, (byte)(y >> 8), 0, 0
    };
    return new UUID(bytes, 0);
}

// Verbatim from OpenSim.Framework/Util.cs ParseFakeParcelID(UUID, out ulong,
// out uint, out uint, out uint), 2521-2528: the five-argument form
// LureModule.OnTeleportLureRequest 192-201 calls on the lure id a viewer's
// TeleportLureRequest carries. It is the non-validating overload - unlike
// 2509-2519 it has no `return false` at all, so any UUID parses, a real one
// included - and the x, y and z reads are the pinned assembly's own
// OpenMetaverse.Utils.BytesToUInt at offsets 8 and 12, with z the high half of
// the same eight bytes at offset 8.
static (ulong Handle, uint X, uint Y, uint Z) ParseFakeParcelIDWithZ(UUID parcelID)
{
    byte[] bytes = parcelID.GetBytes();
    ulong regionHandle = Utils.BytesToUInt64(bytes);
    uint x = Utils.BytesToUInt(bytes, 8) & 0xffff;
    uint z = (Utils.BytesToUInt(bytes, 8) & 0xffff0000) >> 16;
    uint y = Utils.BytesToUInt(bytes, 12) & 0xffff;
    return (regionHandle, x, y, z);
}

// Verbatim from OpenSim.Framework/Util.cs ParseFakeParcelID(UUID, out ulong,
// out uint, out uint), 2509-2519: the validating four-argument form the
// RemoteParcelRequest cap reads with. It is recorded beside the lure's read so
// a fixture reader can see which ids the two disagree on.
static bool Util_ParseFakeParcelID_Validating(UUID parcelID, out ulong regionHandle, out uint x, out uint y)
{
    byte[] bytes = parcelID.GetBytes();
    regionHandle = Utils.BytesToUInt64(bytes);
    x = Utils.BytesToUInt(bytes, 8) & 0xffff;
    y = Utils.BytesToUInt(bytes, 12) & 0xffff;
    // validation may fail, just reducing the odds of using a real UUID as encoded parcel
    return (bytes[0] == 0 && bytes[4] == 0 && // handler x,y multiples of 256
                 bytes[9] < 64 && bytes[13] < 64 && // positions < 16km
                 bytes[14] == 0 && bytes[15] == 0);
}

// One byte of a UUID, replaced. Used to build the ids the validating read
// refuses without hand-writing sixteen bytes.
static UUID FlipByte(UUID parcelID, int index, byte value)
{
    byte[] bytes = parcelID.GetBytes();
    bytes[index] = value;
    return new UUID(bytes, 0);
}

// Verbatim from OpenSim.Framework/Util.cs BytesToUInt64Big(byte[]), 2476-2481:
// zero when fewer than eight bytes arrive, otherwise the first eight,
// big-endian. LandManagementModule.cs 2227 reads the request's region_handle
// OSDBinary with it, behind the `tmp is OSDBinary` type test at 2223, so a
// wrong-typed element never reaches the cast.
static ulong BytesToUInt64Big(byte[] bytes)
{
    if (bytes.Length < 8) return 0;
    return ((ulong)bytes[0] << 56) | ((ulong)bytes[1] << 48) | ((ulong)bytes[2] << 40) | ((ulong)bytes[3] << 32) |
        ((ulong)bytes[4] << 24) | ((ulong)bytes[5] << 16) | ((ulong)bytes[6] << 8) | (ulong)bytes[7];
}

// Verbatim arithmetic from LandManagementModule.GetLandObjectClippedXY, 985-1018:
// round half to even, clamp to the region, then divide by Constants.LandUnit (4).
// This is the clipped lookup the cap uses; it is distinct from the truncating
// GetLandObject(float, float), which casts toward zero and returns null off-region.
static (int cx, int cy) ClippedCell(float x, float y, int regionSizeX, int regionSizeY)
{
    int avx = (int)MathF.Round(x);
    if (avx < 0)
        avx = 0;
    else
    {
        if (avx >= regionSizeX)
            avx = regionSizeX - 1;
        avx /= 4; // Constants.LandUnit
    }
    int avy = (int)MathF.Round(y);
    if (avy < 0)
        avy = 0;
    else
    {
        if (avy >= regionSizeY)
            avy = regionSizeY - 1;
        avy /= 4;
    }
    return (avx, avy);
}

// Verbatim lastX/lastY walk from LandObject.UpdateGeometryValues, 1203-1253:
// x is the outer loop 0..W, y the inner 0..H, lastX/lastY take the final marked
// cell. A parcel's fake id packs that extent corner, not the click point.
static (int lastX, int lastY) LastCell(bool[,] bitmap, int w, int h)
{
    int lastX = 0, lastY = 0;
    for (int x = 0; x < w; x++)
        for (int y = 0; y < h; y++)
            if (bitmap[x, y])
            {
                lastX = x;
                lastY = y;
            }
    return (lastX, lastY);
}

// Verbatim from OpenSim.Framework/Util.cs RegionHandleToWorldLoc(ulong, out
// uint, out uint), 426-430: the handle's high half is the world X, the low
// half the world Y. LandManagementModule.cs 2235 splits the requested
// region_handle with it before the GetRegionByPosition lookup at 2236.
static (uint x, uint y) RegionHandleToWorldLoc(ulong handle)
{
    uint X = (uint)(handle >> 32);
    uint Y = (uint)(handle & 0xfffffffful);
    return (X, Y);
}

// Verbatim from OpenSim.Framework/Util.cs UIntsToLong(uint, uint), 398-401.
// GridRegion.RegionHandle (IGridService.cs 496-499) is this over the region's
// two loc cells, so the handle a remote branch packs is computed from the
// reply's locX/locY and is not itself a reply field.
static ulong UIntsToLong(uint X, uint Y)
{
    return ((ulong)X << 32) | (ulong)Y;
}

// Verbatim arithmetic from LandManagementModule.RemoteParcelRequest's remote
// region_handle branch, 2235-2256: the handle's world point (2235), the
// region the grid named's loc off it (2239-2240), the request point on
// (2241-2242), and the pair reset to the request point when either axis
// reaches the region's size (2243-2247). The loc and size cells are GridRegion's
// int fields (IGridService.cs 229-248): 2239-2240 cast them to uint, and the
// 2243 comparison reads uint against int, which C# widens to long — the same
// order as the unsigned comparison for the non-negative sizes a grid answers.
// C#'s arithmetic context is unchecked by default, so the subtraction and the
// addition wrap; the `unchecked` block keeps that when the oracle itself is
// built with overflow checks on. The `(int)wx` cast at 2236 is the lookup's
// argument, not part of the answered id, so it is not recorded here.
static (uint wx, uint wy, bool clamped) RemoteAdjust(
    ulong handle, int locX, int locY, int sizeX, int sizeY, uint x, uint y)
{
    unchecked
    {
        (uint ax, uint ay) = RegionHandleToWorldLoc(handle);
        uint wx = ax;
        uint wy = ay;
        wx -= (uint)locX;
        wy -= (uint)locY;
        wx += x;
        wy += y;
        if ((long)wx >= sizeX || (long)wy >= sizeY)
        {
            wx = x;
            wy = y;
            return (wx, wy, true);
        }
        return (wx, wy, false);
    }
}

var sb = new StringBuilder();
sb.Append("# Q701a/Q701c parcel-id oracle\n");
sb.Append($"# pin {Pin}\n");
sb.Append("# UUID + LLSDxmlEncode2 from UtopiaSkye.OpenMetaverse 1.2.9\n");

// --- 1. synthetic fake ids ---------------------------------------------------
// The three region handles a 256 m, 1000x1001 m and 1024 m region carry, and
// the x/y the cap can be asked for, including the 256 m edge the clipped lookup
// clamps and the truncating lookup would reject.
ulong[] handles =
{
    ((ulong)256 * 256 << 32) | ((ulong)256 * 256),
    ((ulong)1000 * 256 << 32) | ((ulong)1001 * 256),
    ((ulong)1024 * 256 << 32) | ((ulong)1024 * 256),
};
uint[] xs = { 0, 4, 12, 128, 252, 255, 256 };
uint[] ys = { 0, 8, 60, 132, 252, 255 };
foreach (ulong h in handles)
    foreach (uint x in xs)
        foreach (uint y in ys)
        {
            UUID u = BuildFakeParcelID(h, x, y);
            sb.Append(
                $"fake handle={h} x={x} y={y} uuid={u} " +
                $"bytes={BitConverter.ToString(u.GetBytes()).Replace("-", "").ToLowerInvariant()}\n");
        }
sb.Append($"zero uuid={new UUID()}\n");

// --- 1b. the four-argument build and the five-argument read (Q863) -----------
// LureModule.OnStartLure 144-190 packs the lure target's position with
// BuildFakeParcelID(regionHandle, x, y, z + 2) and
// LureModule.OnTeleportLureRequest 192-201 unpacks it again with the
// five-argument ParseFakeParcelID, so the two halves of the lure meet on these
// two overloads and on nothing else. The z rows fix bytes 10-11 against a port
// that leaves them zero (the three-argument form), that puts z where y goes
// (12-13) or that reads it as the low half of the word at offset 8 - which is
// x, and which is what a reader of `(BytesToUInt(bytes, 8) & 0xffff)` gets.
// z = 256 and z = 300 are there for the same reason x = 256 is above: a byte
// mask differs from a sixteen-bit one only past 255, and 300 is not a power of
// two, so a swapped pair inside the word shows too.
uint[] zs = { 0, 2, 8, 255, 256, 300 };
foreach (ulong h in handles)
    foreach (uint z in zs)
    {
        UUID u = BuildFakeParcelIDWithZ(h, 4, 8, z);
        sb.Append(
            $"fakez handle={h} x=4 y=8 z={z} uuid={u} " +
            $"bytes={BitConverter.ToString(u.GetBytes()).Replace("-", "").ToLowerInvariant()}\n");
    }

// The round trip and the discriminating pairs, both directions. x, y and z are
// kept apart in every row, so a parse that answers x for z - which is what
// reading the low half of the word at offset 8 gives - differs on all but the
// (0, 0, 0) row. 300 and 257 are past a byte mask and 257 is not a power of
// two, so a port that masks a coordinate to eight bytes or swaps the two halves
// of a word differs on more than one. (20000, 8, 2) is the row the validating
// overload at 2509-2519 refuses, its x putting 78 in bytes[9] against the
// `< 64` test; the lure's read accepts it and answers 20000, which is the
// difference between the two overloads the row depends on.
(uint X, uint Y, uint Z)[] lure_points =
{
    (4, 8, 2), (2, 8, 4), (4, 2, 8), (8, 4, 2),
    (0, 0, 0), (255, 255, 257), (300, 8, 2), (4, 300, 2), (20000, 8, 2),
};
foreach ((uint x, uint y, uint z) in lure_points)
{
    UUID u = BuildFakeParcelIDWithZ(handles[0], x, y, z);
    var (h, px, py, pz) = ParseFakeParcelIDWithZ(u);
    bool validating = Util_ParseFakeParcelID_Validating(u, out _, out _, out _);
    sb.Append(
        $"lure x={x} y={y} z={z} uuid={u} handle={h} readx={px} ready={py} readz={pz} " +
        $"validating={validating} " +
        $"bytes={BitConverter.ToString(u.GetBytes()).Replace("-", "").ToLowerInvariant()}\n");
}

// The validating overload's refusals, read with the lure's non-validating one.
// Each id here fails 2509-2519 and still parses at 2521-2528, so the two
// overloads are witnessed apart rather than assumed.
UUID[] refused =
{
    FlipByte(BuildFakeParcelIDWithZ(handles[0], 4, 8, 2), 0, 1),
    FlipByte(BuildFakeParcelIDWithZ(handles[0], 4, 8, 2), 4, 2),
    FlipByte(BuildFakeParcelIDWithZ(handles[0], 4, 8, 2), 14, 1),
    BuildFakeParcelIDWithZ(handles[0], 20000, 8, 2),
};
foreach (UUID u in refused)
{
    var (h, px, py, pz) = ParseFakeParcelIDWithZ(u);
    bool validating = Util_ParseFakeParcelID_Validating(u, out _, out _, out _);
    sb.Append(
        $"refused uuid={u} handle={h} readx={px} ready={py} readz={pz} validating={validating}\n");
}

// --- 2. LLSD reply via the real LLSDxmlEncode2 -------------------------------
// LandManagementModule.RemoteParcelRequest 2286-2290. A resolved id encodes as
// <uuid>text</uuid>; the zero id the cap falls back to encodes as <uuid />.
foreach (UUID pid in new[] { BuildFakeParcelID(handles[0], 4, 8), new UUID() })
{
    var enc = LLSDxmlEncode2.Start();
    LLSDxmlEncode2.AddMap(enc);
    LLSDxmlEncode2.AddElem("parcel_id", pid, enc);
    LLSDxmlEncode2.AddEndMap(enc);
    byte[] buf = LLSDxmlEncode2.EndToBytes(enc);
    sb.Append($"reply {pid} = {Encoding.UTF8.GetString(buf)}\n");
}

// --- 3. clipped lookup cells (256 m region, 64 x 64 cells) -------------------
int[][] pts =
{
    new[] { 0, 0 }, new[] { 255, 255 }, new[] { 256, 256 }, new[] { 300, 5 },
    new[] { -1, 7 }, new[] { 127, 129 }, new[] { 128, 128 },
};
foreach (int[] p in pts)
{
    var (cx, cy) = ClippedCell(p[0], p[1], 256, 256);
    sb.Append($"clip x={p[0]} y={p[1]} cell={cx},{cy}\n");
}

// --- 4. per-parcel extent (lastX/lastY) over sample bitmaps ------------------
// An L plus a stray cell at x=3,y=0 makes the final marked cell (3, 0), so the
// parcel's fake id packs (12, 0), not the shape's bounding box.
bool[,] bm = new bool[4, 4];
for (int y = 1; y <= 3; y++) { bm[1, y] = true; bm[2, y] = true; }
bm[3, 0] = true;
var (lx, ly) = LastCell(bm, 4, 4);
sb.Append($"extent lastX={lx} lastY={ly} fake={BuildFakeParcelID(handles[0], (uint)(lx * 4), (uint)(ly * 4))}\n");
// A plain rectangle x 0..1, y 0..1 packs its far corner (4, 4).
bool[,] rect = new bool[2, 2];
rect[0, 0] = rect[0, 1] = rect[1, 0] = rect[1, 1] = true;
var (rx, ry) = LastCell(rect, 2, 2);
sb.Append($"rect lastX={rx} lastY={ry} fake={BuildFakeParcelID(handles[0], (uint)(rx * 4), (uint)(ry * 4))}\n");

// --- 5. the region_handle read: Util.BytesToUInt64Big -------------------------
// LandManagementModule.cs 2227 reads the request's region_handle OSDBinary with
// Util.BytesToUInt64Big. Each of the three handles above is recorded in both
// directions, because the viewer echoes back a handle the cap packed, and none
// of the three is byte-palindromic: a little-endian reader differs on every
// one. The short inputs answer 0, and the two 11-byte inputs answer from their
// first eight bytes, so a reader that zero-pads on the left, that reads the
// last eight, or that takes the whole array differs on every one of them.
foreach (ulong h in handles)
{
    byte[] big =
    {
        (byte)(h >> 56), (byte)(h >> 48), (byte)(h >> 40), (byte)(h >> 32),
        (byte)(h >> 24), (byte)(h >> 16), (byte)(h >> 8), (byte)h,
    };
    sb.Append(
        $"b2u handle={h} len={big.Length} " +
        $"bytes={BitConverter.ToString(big).Replace("-", "").ToLowerInvariant()} " +
        $"value={BytesToUInt64Big(big)}\n");
}
byte[][] reads =
{
    Array.Empty<byte>(),
    new byte[] { 1, 2, 3, 4, 5, 6, 7 },
    new byte[] { 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00 },
    new byte[] { 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xAA, 0xBB, 0xCC },
    new byte[] { 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B },
};
foreach (byte[] input in reads)
{
    sb.Append(
        $"b2u len={input.Length} " +
        $"bytes={BitConverter.ToString(input).Replace("-", "").ToLowerInvariant()} " +
        $"value={BytesToUInt64Big(input)}\n");
}

// --- 6. the remote branches (Q701c) -------------------------------------------
// LandManagementModule.RemoteParcelRequest 2233-2258 (the remote
// region_handle branch) and 2268-2274 (the remote region_id branch). The two
// grid reads themselves — GetRegionByPosition (GridServicesConnector.cs
// 257-291) and GetRegionByUUID (219-249) — are Q29c's, and their wire forms
// are asserted in crates/ferroan-region/src/grid.rs; what this section records
// is the arithmetic the cap runs on the region the grid answers: the handle's
// world split, the handle GridRegion packs from the reply's loc cells, the
// subtract/add/clamp sequence under C#'s wrapping uint arithmetic, and the
// fake id each branch assembles. A region the grid does not answer is the
// connector's null (248, 290) and the zero id of section 1, not an error.

// 6a. The world split, LandManagementModule.cs 2235: each of the three
// fixture handles splits into its own world coordinates, so a reader that
// swaps the halves, reads them little-endian or shifts by 24 differs on all
// three.
foreach (ulong h in handles)
{
    var (split_x, split_y) = RegionHandleToWorldLoc(h);
    sb.Append($"r2w handle={h} x={split_x} y={split_y}\n");
}

// 6b. The loc cells pack into the handle GridRegion answers: the property is
// UIntsToLong(RegionLocX, RegionLocY) (IGridService.cs 496-499). The two
// transposed pairs differ, so a packer that swaps the cells differs on both;
// the three round trips bind the fixture handles to their own locs.
foreach ((uint pack_x, uint pack_y) in new[]
{
    ((uint)512, (uint)256),
    ((uint)256, (uint)512),
    ((uint)65536, (uint)65536),
    ((uint)256000, (uint)256256),
    ((uint)262144, (uint)262144),
})
{
    sb.Append($"l2h locX={pack_x} locY={pack_y} handle={UIntsToLong(pack_x, pack_y)}\n");
}

// 6c. The remote region_handle branch. Each case names the requested handle,
// the region the grid answers for it and the request point, and records the
// adjusted pair, whether the clamp reset it, the handle the branch packs and
// the fake id the answer carries. The cases between them fix the arithmetic:
//
// R1's handle sits 20 m inside the answered region's Y edge, so the loc
// subtraction is load-bearing: a port that drops it reads wy as 296, clamps,
// and answers (10, 20) where the pin answers (10, 40).
// R2's wy passes the region size, so the clamp resets both axes to the request
// point: a per-axis clamp answers (10, 255), no clamp (10, 300).
// R3's handle sits west of the answered region's loc, so the uint subtraction
// wraps; the wrapped value passes the size and the clamp resets the pair to
// (4, 8) the same as a saturating subtraction would — the case pins the wrap
// against a checked build, which throws where the pin wraps.
// R4 wraps and lands below the size, so no clamp runs and the recorded pair is
// the wrapped sum: a saturating subtraction answers (12, 8) where the pin
// answers (4, 8).
// R5's handle names the fixture region from inside it but is not the region's
// own handle, so the grid answers this region back and the branch takes the
// clipped lookup at the adjusted point (2248-2252): the recorded cell is where
// the lookup lands, and the recorded fake id the synthetic one the sub-branch
// answers when no parcel is there — a frame test answers the parcel's own fake
// id instead, and the cell fixes which point the lookup runs at.
// R0 is the short-handle shape Q701a's found doc pins: a 0- to 7-byte
// region_handle binary reads as handle 0 (Util.cs 2476-2481), takes this
// branch, and splits to the world origin — a grid with a region at (0, 0)
// answers it, and the recorded id packs the request point over the zero
// handle. A port that answered the zero id on sight of handle 0, or that took
// the local branch for it, differs here.
// R6 is the per-axis contrast R2 cannot make: ax sits in range with a nonzero
// offset (30, because the handle's world X is 20 m inside the region) while ay
// clamps, so the pin's reset-both-axes answers (10, 100) where a per-axis
// clamp answers (30, 100).
// R7 and R8 sit exactly on the region size — ay 256 and ax 256 — where the
// pin's `>=` clamps and a `>` port answers the unclamped pair: R7's ax is the
// request point's 7, R8's reset replaces a 256 with the request point's 200.
var remote_cases = new (string name, ulong handle, int locX, int locY, int sizeX, int sizeY, uint x, uint y)[]
{
    ("R0", 0ul, 0, 0, 256, 256, 4, 8),
    ("R1", UIntsToLong(512, 276), 512, 256, 256, 256, 10, 20),
    ("R2", UIntsToLong(512, 456), 512, 256, 256, 256, 10, 100),
    ("R3", UIntsToLong(300, 300), 512, 512, 256, 256, 4, 8),
    ("R4", UIntsToLong(248, 512), 256, 512, 256, 256, 12, 8),
    ("R5", UIntsToLong(65536, 65736), 65536, 65536, 256, 256, 10, 20),
    ("R6", UIntsToLong(532, 456), 512, 256, 256, 256, 10, 100),
    ("R7", UIntsToLong(512, 500), 512, 256, 256, 256, 7, 12),
    ("R8", UIntsToLong(568, 300), 512, 256, 256, 256, 200, 0),
};
foreach (var c in remote_cases)
{
    var (wx, wy, clamped) = RemoteAdjust(c.handle, c.locX, c.locY, c.sizeX, c.sizeY, c.x, c.y);
    ulong infohandle = UIntsToLong((uint)c.locX, (uint)c.locY);
    sb.Append(
        $"remote case={c.name} handle={c.handle} locX={c.locX} locY={c.locY} " +
        $"sizeX={c.sizeX} sizeY={c.sizeY} x={c.x} y={c.y} " +
        $"wx={wx} wy={wy} clamped={clamped.ToString().ToLowerInvariant()} " +
        $"infohandle={infohandle} fake={BuildFakeParcelID(infohandle, wx, wy)}\n");
    if (c.name == "R5")
    {
        var (cx, cy) = ClippedCell((float)wx, (float)wy, c.sizeX, c.sizeY);
        sb.Append(
            $"remote-self case=R5 handle={c.handle} x={c.x} y={c.y} " +
            $"cell={cx},{cy} fake={BuildFakeParcelID(handles[0], wx, wy)}\n");
    }
}

// 6d. The remote region_id branch, 2268-2274: the region the grid answers
// under the requested id contributes only its handle, and the request point
// packs into the fake id as sent — this branch has no adjustment and no clamp,
// so I2's point past the region size packs as written where a port that clamped
// or adjusted would answer 255 or a shifted pair.
foreach ((int ilx, int ily, uint ix, uint iy) in new[]
{
    (512, 768, 100u, 50u),
    (512, 768, 300u, 260u),
})
{
    ulong ih = UIntsToLong((uint)ilx, (uint)ily);
    sb.Append($"remote-id locX={ilx} locY={ily} x={ix} y={iy} handle={ih} fake={BuildFakeParcelID(ih, ix, iy)}\n");
}

byte[] encoded = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false).GetBytes(sb.ToString());
string digest = Convert.ToHexString(SHA256.HashData(encoded)).ToLowerInvariant();
Directory.CreateDirectory(directory);
string casesPath = Path.Combine(directory, "cases.txt");
string digestPath = Path.Combine(directory, "digest.txt");

if (action == "verify")
{
    if (!File.Exists(casesPath) || !File.Exists(digestPath))
    {
        Console.Error.WriteLine("parcel-id fixture is missing");
        return 1;
    }
    byte[] stored = File.ReadAllBytes(casesPath);
    string storedDigest = File.ReadAllText(digestPath).Trim();
    if (!stored.AsSpan().SequenceEqual(encoded) || storedDigest != digest)
    {
        Console.Error.WriteLine($"parcel-id fixture differs: {digest}");
        return 1;
    }
}
else
{
    File.WriteAllBytes(casesPath, encoded);
    File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
}

Console.WriteLine($"parcel-id: {digest}");
return 0;