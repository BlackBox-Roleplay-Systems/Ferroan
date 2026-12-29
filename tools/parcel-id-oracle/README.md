# Parcel-id oracle

`cargo`-free companion to Q701a (P5.11a) and Q701c (P5.11c), the
`RemoteParcelRequest` cap's `parcel_id` resolution and its two remote branches.
It records the ground truth the Rust ports assert in
`crates/ferroan-scene/src/land_id.rs` and `crates/ferroan-region/src/parcel_id.rs`,
so the packing, the handle read, the clipped lookup, the remote-branch
arithmetic and the LLSD reply are compared against the pinned C# libraries and
not a Ferroan round trip.

What it records, and where each piece comes from:

- **Synthetic fake ids.** `Util.BuildFakeParcelID(regionHandle, x, y)`'s 16-byte
  packing (`Source/OpenSim.Framework/Util.cs` 2484-2495) rendered by the real
  `OpenMetaverse.UUID`, for three region handles and the x/y a viewer can ask
  for, including the 256 m edge. The byte array is the pin's; only the rendering
  is delegated to the pinned assembly.
- **The lure's two overloads (Q863).** `LureModule.OnStartLure` packs a lure
  target's position with the **four**-argument `Util.BuildFakeParcelID(ulong,
  uint, uint, uint)` (`Source/OpenSim.Framework/Util.cs` 2497-2507), z
  little-endian at bytes 10-11 where the three-argument form above leaves them
  zero, and `LureModule.OnTeleportLureRequest` 192-201 unpacks it again with the
  **five**-argument, non-validating `ParseFakeParcelID` (2521-2528). The `fakez`
  lines record the four-argument packing for the three fixture handles over
  z = 0, 2, 8, 255, 256 and 300 — 256 and 300 are past a byte mask and 300 is
  not a power of two, so a port that masks z to eight bytes or swaps the halves
  of the word differs — and the `lure` lines record nine round trips over the
  first handle with x, y and z kept apart in every row but the first. The
  `refused` lines are the difference between the two overloads: each is an id
  the validating read at 2509-2519 refuses and the lure's read accepts, so
  `land_id.rs` can be held to the one its caller uses. x = 20000 is the witness
  for that last, putting 78 in bytes[9] against the `< 64` test. The reads are
  the pinned assembly's own `OpenMetaverse.Utils.BytesToUInt64` and
  `BytesToUInt`; the byte arrays and the `& 0xffff` / `>> 16` arithmetic are the
  pin's, copied verbatim and cited in `Program.cs`.
- **The LLSD reply.** `LandManagementModule.RemoteParcelRequest` 2286-2290 runs
  the real `LLSDxmlEncode2`, so a resolved id encodes as
  `<llsd><map><key>parcel_id</key><uuid>…</uuid></map></llsd>` and the zero id
  the cap falls back to encodes as `<uuid />`.
- **The clipped lookup.** `GetLandObjectClippedXY` 985-1018's round-half-to-even,
  clamp and divide by `Constants.LandUnit`, for points on and off the 256 m
  region. This is the clipped lookup the cap uses; it is distinct from the
  truncating `GetLandObject(float, float)`, which casts toward zero and returns
  null off-region.
- **The per-parcel extent.** `LandObject.UpdateGeometryValues` 1203-1253's
  lastX/lastY walk (x outer, y inner), so a parcel's fake id packs its final
  marked cell, not the click point.
- **The region_handle read.** `Util.BytesToUInt64Big`
  (`Source/OpenSim.Framework/Util.cs` 2476-2481), which
  `LandManagementModule.cs` 2227 reads the request's `region_handle` OSDBinary
  with: zero when fewer than eight bytes arrive, otherwise the first eight,
  big-endian. Each of the three handles above is recorded in both directions and
  none is byte-palindromic, so a little-endian reader differs on all three; the
  0-, 7-, 8- and 11-byte inputs then fix the eight-byte rule against a reader
  that zero-pads on either side, reads the last eight, or takes the whole array.
  The `b2u` lines are the values `bytes_to_u64_big_matches_the_pin` asserts.
- **The handle world split and packing (Q701c).** `Util.RegionHandleToWorldLoc`
  (`Util.cs` 426-430), which `LandManagementModule.cs` 2235 splits a requested
  `region_handle` with, recorded as the `r2w` lines; and `Util.UIntsToLong`
  (`Util.cs` 398-401), which `GridRegion.RegionHandle` (`IGridService.cs`
  496-499) is over a region's two loc cells, recorded as the `l2h` lines with a
  transposed pair so a packer that swaps the cells differs. The two reads are
  inverses on the fixture handles, which the `handle_world_loc_and_packing_match_the_pin`
  test asserts.
- **The remote branches (Q701c).** `LandManagementModule.RemoteParcelRequest`
  2233-2258 (the remote `region_handle` branch) and 2268-2274 (the remote
  `region_id` branch), copied verbatim below and cited in `Program.cs`. The
  `remote` lines record the subtract/add/clamp sequence under C#'s unchecked
  uint arithmetic and the fake id each assembles; the `remote-self` line records
  the sub-branch at 2248-2252, where the grid names this region back and the
  clipped lookup runs at the adjusted point; the `remote-id` lines record the
  `region_id` branch, which packs the request point as sent with no adjustment
  and no clamp. The cases fix the arithmetic against a wrong port: R1's handle
  sits inside the answered region so the loc subtraction is load-bearing, R2's
  wy passes the size so the clamp resets both axes, R3 and R4 wrap — R4 landing
  under the size, where a saturating subtraction differs and a checked one
  throws — R5 takes the clipped-lookup sub-branch, R0 is the short-handle shape
  Q701a's found doc pins, and I2's point past the region size packs unclamped.

The arithmetic pieces — the packing, the handle read, the clipped lookup, the
extent walk and the remote-branch arithmetic — are copied verbatim from the pin
below and cited in `Program.cs`; the UUID rendering and `LLSDxmlEncode2` come
from the `UtopiaSkye.OpenMetaverse` 1.2.9 packages the pin references, so the
recorded bytes are the pinned ones.

OpenSim-NGC/OpenSim-Tranquillity @ `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

## Regenerating

The oracle is not wired into `cargo xtask`; run it with the .NET SDK directly.
It needs no reference checkout, only the two NuGet packages.

```
dotnet run --project tools/parcel-id-oracle -- generate fixtures/parcel-id
dotnet run --project tools/parcel-id-oracle -- verify   fixtures/parcel-id
```

`generate` writes `fixtures/parcel-id/cases.txt` and its `digest.txt`;
`verify` rebuilds the document and requires the same bytes. The committed
fixture is what the Rust tests' expected values come from.