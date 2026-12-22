# Parcel info observations from Pin10

`observations.json` records what the pinned
`LandManagementModule.ClientOnParcelInfoRequest`
(`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`
2296-2373 at Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) caches and
answers for 38 inputs, with the reply datagram each one put on the wire.
`tools/parcel-info-oracle` produces the file: a real `Scene` over a real
`RegionInfo`, the module installed through `Initialise`, `AddRegion` and
`RegionLoaded`, the parcel added through the public `AddLandObject` so the
geometry pass writes the fake id, the handler invoked by reflection where the
client's event lands it, and the reply captured off a loopback socket from the
pin's own UDP stack — the real `LLUDPServer`, `LLUDPClient` and
`ThrottleRates`, with `DequeueOutgoing` driven by hand. The cache is the
module's own static `ExpiringCacheOS<UUID, ExtendedLandData>`, observed by
reflection. Nothing here reimplements a decision the pin makes.

Each record carries the input (`cases[].input`: the parcel's cells, name,
description, flags, dwell, sale price, auction id, landing point, box and area,
the region name, world loc and stored maturity, whether the region registers the
`DefaultDwellModule` and a land service, and the steps) and what the pin observed
per step (`cases[].observed.steps[]`: the requested id, what
`Util.ParseFakeParcelID` made of it — the out values are recorded even when the
validation rejects the id — the datagram in hex or null, the exception the
handler threw or null, the cache state after the step, and the stored parcel
after the step). `cases[].observed` also carries the region handle, the parcel's
fake id and local id, and the recorded `GetLandData` calls of a case with a land
service.

## Case design

- The row's three maturity sources stay distinct across ten cases. The stored
  region maturity goes through `ConvertMaturityToAccessLevel` into the access
  level the miss captures (2323), back through `ConvertAccessLevelToMaturity`
  into the HACK `RegionInfo`'s settings (2368), and through both again into the
  reply's base byte (`LLClientView.cs` 3847): `maturity-0`, `maturity-1` and
  `maturity-2` keep their value, while `maturity-3` and `maturity-negative` land
  on 0 through the uint cast. The `ForSale` bit (`1 << 7`, 3848-3849) and the
  group-owned bit (`0x04`, 3851-3852) are then OR-ed onto that byte and never
  folded into it: `forsale-bit`, `group-owned-bit` and `forsale-group-bits` give
  `0x81`, `0x06` and `0x86`, so an implementation that folds a bit into the
  chain — or reads the maturity off the land flags — cannot match.
- `maturity-frozen-at-miss` records where the byte's region source is read: the
  access level is captured at the miss and frozen in the entry, so a maturity
  change between two requests does not reach the second one, which keeps
  building its HACK `RegionInfo` from the cached access (2368).
- The three id forms the handler accepts: the parcel's own fake id
  (`GetLandObjectByfakeID`'s exact-map hit, 941-947, before its clipped fallback
  949-952) in `own-fakeid`; a synthetic point inside the parcel in
  `synthetic-inside`, which misses the map, resolves through the clipped lookup
  (985-1018) and still answers with the requested id echoed back (2357); and a
  point the clipped lookup has to clamp, `clipped-clamp` at x = 300 against a
  256 m region, where the round-and-clamp takes 255 and finds the east parcel
  while a truncating lookup would refuse. That case also shows the reply's
  `GlobalX` following the world loc plus the PARSED x, not the clipped one.
- The two ids that never reach the land store: `zero-id` returns at 2298-2299
  before the cache is touched (the id itself still parses — the zero check is
  the handler's, not `ParseFakeParcelID`'s), and `unparseable-id` sends byte 9
  at 64 so the position check at `Util.cs` 2517 rejects it; the loop breaks with
  data null and the `Add` at 2339 stores that null, so the second request hits
  the cached null, sends nothing, and still refreshes the entry's expiry.
- The five `bad-byte` cases complete the pin's validation record:
  `ParseFakeParcelID` (`Util.cs` 2509-2519) tests six conditions —
  `bytes[0] == 0`, `bytes[4] == 0`, `bytes[9] < 64`, `bytes[13] < 64`,
  `bytes[14] == 0` and `bytes[15] == 0` — and each case puts one byte at a
  value the pin refuses (64 where the check is `< 64`, 1 where it is `== 0`)
  with every other validation byte passing, so the recording attributes each
  rejection to its own byte and records `ok: false` with the out values the
  pin's parser read before the refusal. `unparseable-id` covers byte 9; the
  parse agreement test reads all six conditions against those recorded
  answers, and a port that dropped any one of them parses its case where the
  pin refused. None of the five answers a reply: like `unparseable-id` the
  handler caches the null and sends nothing.
- `gap-cell` records the handler's escape hatch: the clipped lookup indexes
  `m_landList[0]` on an unmarked cell and its `catch` takes only
  `IndexOutOfRangeException` (1013-1016), so the `KeyNotFoundException` escapes
  the handler — the `Add` never runs, nothing is cached and nothing is sent.
- The two foreign-handle cases split on the land service. With the stock local
  connector (`remote-with-connector`) `GetLandData` answers null, the null is
  cached and nothing is sent, and the call's arguments are recorded — the parsed
  handle, x and y of the requested id. Without one (`remote-without-connector`)
  `RequestModuleInterface` answers null and the pin's null-reference at
  2331-2333 escapes the handler, so nothing is cached. The remote land fetch
  itself is Q701c's; these two record what the local handler does around it.
- The 30 s window has four rules and one case each. `dwell-truncate` records the
  module's in-place `(int)` cast on the cached `LandData` — the same object the
  store holds — so the first reply carries 12.0, the store reads 12.0, and the
  second request serves the truncated value; `dwell-module-absent` shows the
  truncation is gated on the module (`DwellModule.cs` 52-63, handler 2349) and
  the fraction goes out untouched without it. `cache-hit-stale` records the two
  staleness rules the window has: `UpdateLandObject` (252-275) replaces the
  stored `LandData`, so a cache hit keeps the miss-time name while the region
  name is read live at send time (2364) — the hit answers `First Name` and
  `Renamed`. `cache-refresh` moves the cache's clock origin past the expiry and
  records the hit answering anyway and moving the expiry to now + 30000 without
  testing the old one (`ExpiringCacheOS.TryGetValue` 296-323), then the private
  `Purge` (101-144) removing what is strictly past due and the next request
  missing and re-adding.
- The reply's position fields: `world-loc-modulo` shows the HACK `RegionInfo`
  (2362-2367) round-tripping `WorldLocX` through the setter's `* 256` and the
  getter's `/ 256`, so a world loc above 2^24 keeps only its low 24 bits and
  `GlobalX` follows; `user-location-zero-box-centre` shows the zero landing
  point falling back to the box centre, `(AABBMax + AABBMin) * 0.5`
  (`LLClientView.cs` 3854-3858), from a box whose z sources are -10 and 20.
- The text cuts are measured, not assumed: `name-cut` (100 characters) records
  what `Utils.StringToBytes(land.Name, 63)` leaves, `desc-cut` (300) the same
  at 255, and `name-nul` records a NUL character in the source ending the name
  early with the terminator appended.
- The four wide cases say what the cap counts, because ASCII cannot tell a byte
  from a character. `name-wide` and `desc-wide` carry 200 two-byte characters
  (400 UTF-8 bytes) and `name-straddle` and `desc-straddle` carry three-byte
  ones, 30 and 100 of them. The name's 62-byte room takes 31 two-byte
  characters and 20 three-byte ones, leaving two bytes unused in the second: a
  cut landing inside a character would fill all 62 and a count of characters
  would send 90. The recorded datagrams carry those three shapes — 140 bytes for
  `name-wide`, the same 63-byte field `name-cut` leaves, 138 for
  `name-straddle`, whose field is 61 — and the description's 254-byte room does
  the same at 127 and 84 characters (345 and 343 bytes).
- `simname-long` is the one field the one-argument call (3862) carries no cap
  for, and the capture answers what it was written to ask: the pin sends all
  301 bytes a 300-character region name produces under a length byte of 45 —
  `301 & 0xFF`, the field's one-byte width truncating while the data does not —
  so the datagram runs to 374 bytes and a reader that trusts the length takes
  the rest of the region name for `SnapshotID`, `Dwell`, `SalePrice` and
  `AuctionID`. `simname-wide` repeats it with 200 two-byte characters: 401
  bytes under a length byte of 145, a 474-byte datagram. TB298 records the same
  library behaviour at `RegionInfo.SimName`; Ferroan cuts this field to the
  width it holds and reports `parcel.info-text`, so the replay test compares
  the two forms field by field instead of pretending they agree.
- `auction-wrap` records the `(int)land.AuctionID` cast (3866) turning uint
  4294967295 into -1.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-info generate
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-info verify
```

`verify` rebuilds the observations and compares the file byte for byte. The
build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the shared
reference is a depth-1 clone and Nerdbank.GitVersioning fails with "Shallow clone
lacks the objects required to calculate version height" (`docs/found/Q341.md`
records the failure and both repairs). The repair used here fetches the missing
chain from a sibling task's clone:

```sh
git -C .scratch/oracle-sources/OpenSim-Tranquillity fetch --deepen=40000 \
    <the sibling clone's OpenSim-Tranquillity> \
    7dbaf74dd6d4c520d31875b7e37a31fade29323a
```

The revision in the file must be the Pin10 row of `docs/REFERENCES.md`. A
rewound entry's expiry records its whole seconds past the cache's clock origin
and a past-due entry records -1000, the first whole second past due: the
overshoot is the harness's elapsed time, not the pin's behaviour, so `verify`
compares the file byte for byte without carrying that jitter.