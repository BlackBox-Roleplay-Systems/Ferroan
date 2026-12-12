# World-map block fixtures

`blocks.json` and `queue.json` are the output of [the world-map
oracle](../../tools/world-map-oracle/README.md) at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`. `blocks-digest.txt` and
`queue-digest.txt` are the SHA-256 of each file, including its trailing
newline. `cargo xtask world-map generate` writes all four and
`cargo xtask world-map verify` repeats the observations and compares them byte
for byte.

The datagrams are captured off a real `LLUDPClient` through a real
`LLUDPServer`, so a byte here is a byte the pinned C# put on a socket, not a
description of one.

## blocks.json

Three pinned methods run, and nothing else decides a value:
`WorldMapModule.RequestMapBlocks` (WorldMapModule.cs 911-984),
`WorldMapModule.MapBlockFromGridRegion` (1110-1140) and
`LLClientView.SendMapBlock` (LLClientView.cs 2119-2240). `flags` names the ten
flags every row is copied for: the two the reply distinguishes, the two above
the single-cell bit, the mask itself and a value past it.

`rows` — 33 grid regions. Each carries the object the oracle built, the keys
`ToKeyValuePairs` (IGridService.cs 411-439) wrote for it, the region the pin
read back out of those keys with its own dictionary constructor (326-409), and
the block each of those two makes for every flag. The round trip is kept so a
field the copy reads cannot be mistaken for a field the port invented.

- `square-256`, `varregion-512x256`, `varregion-256x512`, `no-images`,
  `access-255`, `size-zero`, `region-flags`, `empty-name`, `negative-loc` —
  the shapes a shipped grid stores. `negative-loc` is a region west of the
  origin: the cell casts at 1135-1138 are unchecked, so it answers 65535 and
  65534 rather than failing.
- `long-name` (300 characters), `utf8-name` (`Étage région 🦊 ini`) and
  `no-name` — the name field's limits. `Util.osUTF8Getbytes` reads at most 254
  code units and writes at most 254 bytes, then a terminator, so a 300-character
  name loses its tail.
- `null-region` — `MapBlockFromGridRegion` with a null region answers
  `SimAccess.NonExistent` (255) and the zero image id and leaves the rest of
  the block alone.
- `missing-sizeY`, `sizeX-512-without-sizeY`, `sizeX-512-with-sizeY`,
  `missing-sizeX`, `both-sizes-missing` — the constructor's `sizeY` branch
  (342-345) assigns `RegionSizeX`, not `RegionSizeY`, in its `else`. A row with
  no `sizeY` therefore ends at 256 × 0 whatever its `sizeX` said: 512 with no
  `sizeY` is overwritten with 256, and 512 with a `sizeY` keeps 512. The pair of
  cases is what tells the overwrite apart from a plain default.
- `bad-access` (`OverflowException`), `empty-access`, `bad-uuid`, `bad-locX`,
  `nbsp-locX` and `nbsp-access` (each `FormatException`) and `bad-texture` — what
  a malformed cell does. The first six throw, and
  `GridServicesConnector.GetRegionRange` catches every exception and answers an
  empty list (468-473), so a region whose row cannot be read empties the whole
  range. `bad-texture` does not throw: `UUID.TryParse` leaves the field at zero.
  The two `nbsp` rows carry a leading U+00A0 in `locX` and in `access`:
  `Convert.ToInt32` and `Convert.ToByte` trim U+0009 through U+000D and U+0020
  and no more, measured over seventeen code points in
  [Q568](../../docs/found/Q568.md), so a Unicode space is a throw here and a plain
  `str::trim` would read the cell.
- `bad-flags` and `bad-owner` (each `FormatException`) — the two keys the
  constructor hard-reads that the block copy never carries: `flags` through
  `Convert.ToInt32` (357-358) and `owner_uuid` through `new UUID(ToString())`
  (396-397). A malformed cell in either throws exactly like `bad-uuid` does,
  and the connector's catch empties the whole range.
- `braced-texture`, `urn-texture`, `braced-uuid`, `braced-owner` and
  `tailed-uuid` — the two id readers accept less than a general UUID parser
  does, and they do not accept the same things as each other. `new UUID(string)`
  refuses a braced id and throws `FormatException`, so `braced-uuid` — the base
  row's own id between braces — and `braced-owner` are throws like the two above
  and empty the whole range. `UUID.TryParse` refuses the same two spellings
  without throwing and leaves its `out` parameter at zero: `braced-texture`
  reads back with `terrain_image` `00000000-0000-0000-0000-000000000000` and
  `urn-texture` with `parcel_image` the same, each row otherwise reading whole.
  A parser that took either spelling would copy `11111111-…` and `aaaaaaaa-…`
  into the block's map-image id, which the pin never read, and would answer a
  range the pin emptied. The two readers also part company on the other side:
  `tailed-uuid` carries a valid id followed by an `x`, which the constructor
  reads — `region_id` comes back `11111111-2222-3333-4444-555555555555`, the
  tail ignored, and all ten blocks are built — while `UUID.TryParse`, whose
  acceptance is the whole text, would refuse the same cell and empty the range.
  That row is what pins the constructor as the reader of `uuid` and `owner_uuid`
  rather than the lenient one.
- `lenient-serverHttpPort` — what does not throw: `serverPort` and
  `serverHttpPort` go through `TryParse` (370-383), so a cell they refuse
  leaves the port at 0 and the row reads. A port may ignore those keys; it may
  not ignore the two above.

`packets` — 26 `SendMapBlock` calls, each with the blocks it was given and the
datagrams that came back. `one-block` through `high-loc` cover the field order,
the batch bound of ten (WorldMapModule.cs 1095-1099, so 9, 10 and 11 straddle
it), the flag masking at 1084 and a cell at the top of the `u16` range. The
whole-batch Size decision at LLClientView.cs 2129-2141 has three cases:
`big-sizes` with both sizes above 256, `tall-sizes` with a narrow region whose
`SizeY` is 512, and `wide-sizes` with a wide region whose `SizeX` is 512 and no
other region above 256. Neither term of `ut > 256` can be dropped without a
recorded datagram changing. `zero-blocks` sends nothing at all.

The five name-boundary cases are the name field's own write limit.
`Util.osUTF8Getbytes` reads at most `maxdstlen - 1` code units and writes at
most that many bytes, 254 for the 255 the call at LLClientView.cs 2167 passes
(Util.cs 2993-2994), and each width stops at its own bound: two bytes at 3016,
a surrogate pair at 3029, three at 3051. Every other recorded name is ASCII or
short enough that none of the three bounds has a capture, so:

| case | name | field | what it proves |
| --- | --- | --- | --- |
| `wide-cut` | 200 × U+00C9 | 254 bytes + terminator | 127 two-byte characters fill the room and the 128th stops at 3016 |
| `two-byte-at-the-edge` | 253 × `n` + `É tail` | 253 bytes + terminator | one byte of room is not two, so the pair is dropped whole and the field does not run past 255 |
| `triple-cut` | 100 × U+4E00 | 252 bytes + terminator | 84 three-byte characters fill the room and the 85th stops at 3051, one byte tighter than a port that reserves three |
| `astral-fits` | 125 × U+00C9 + 🦊 + ` tail` | 254 bytes + terminator | a pair needs four bytes and 3029 reserves three, so at 250 it fits whole and the tail is not reached |
| `astral-cut` | 126 × U+00C9 + 🦊 + ` tail` | 252 bytes + terminator | at 252 it does not fit, 3029 breaks, and the pair is dropped rather than written as a half |

The last six are the payload cut and its controls. `LLUDPServer.MAXPAYLOAD` is
1200 (LLUDPServer.cs 239): a datagram arms at that less the 31-byte header
(LLClientView.cs 2155), and while the Size block is on every entry written
takes its own four off that arm as it is written (2178-2179, the pin's own
comment "2 shorts per entry"), so a batch of ten long-named regions crosses
it, and a cut re-arms the carried entry's four with the next datagram
(2213-2216):

| case | blocks | datagrams | what it proves |
| --- | --- | --- | --- |
| `split-long-names` | 10 × 200-character names | 948, 719, 719 | four blocks, then three, then three; the block that crossed starts the next datagram |
| `split-with-sizes` | the same with one region above 256 | 964, 731, 731 | every datagram writes the sizes of the blocks it carries, and every entry takes its own four off the room |
| `split-per-entry-reserve` | 10 × 84-character names — 113-byte blocks with their terminators — one region above 256 | 1085, 149 | the per-entry reserve's own window: the pin cuts after nine, the tenth block at 1161 against a room of 1129, where a reserve taken once per datagram fits all ten into one 1202-byte datagram, two bytes past MAXPAYLOAD |
| `split-four-long` | 4 × 253-character names — 282-byte blocks — one region above 256 | 890, 318 | the second window: the pin cuts after three, the fourth at 1159 against 1153, where the once-per-datagram reserve fits all four |
| `split-name-bound` | 10 × 255-character names | 1164, 881, 881 | the cut at the name field's own limit |
| `mixed-sizes` | 10 short names, the last region 1024 × 512 | 442 | one size above 256 turns the Size block on for the whole batch, including the blocks before it, with no cut |

`envelopes` — 9 grid range exchanges, both halves of them.
`GridServicesConnector.GetRegionRange` (425-474) builds the request with
`ServerUtils.BuildQueryString`, posts it, parses the reply with
`ServerUtils.ParseXmlResponse` and reads every `Dictionary<string, object>`
value into a new `GridRegion`; `GridServerPostHandler.GetRegionRange`
(414-461) answers `result["region" + i]` per region, or `result["result"] =
"null"` for none, and writes it with `ServerUtils.BuildXmlResponse`. Neither
method runs here — the oracle references neither project — and both shapes are
rebuilt by hand on real regions: the pinned `ServerUtils.BuildQueryString`,
`BuildXmlResponse` and `ParseXmlResponse`, and `GridRegion`'s dictionary
constructor under the connector's 468-473 catch as a try around it. So `query`
is the form posted, `xml` and `xml_hex`
are the bytes answered (UTF-8 without a BOM, `Util.UTF8NoBomEncoding`),
`reply_keys` and `reply_values` are what the parser returned in enumeration
order, and `regions` are the rows read back out of them. The cases are one
region, none, three in order, an empty name and no images, a row whose access
the constructor refuses (`OverflowException`, and no regions at all), a row
whose `flags` and whose `owner_uuid` cells the constructor refuses (each
throwing, and no regions at all), one whose `serverHttpPort` the `TryParse`
refuses but whose row still reads, and an empty reply, which the connector's
own length guard never parses.

## queue.json

`WorldMapModule.RequestMapBlocks` keeps `m_mapBlockRequests` (a
`Dictionary<UUID, Queue<MapBlockRequestData>>`) and `spamBlocked` (a
`Dictionary<UUID, double>`) on the module and touches no scene, so the real
method runs here against the pin's own `TestClient` and the two private
dictionaries are read back by reflection. `ClientLoggedOut` (330-340) is
private, so it is invoked by reflection rather than reimplemented. The worker
thread is never started — `StartThreads` runs from `AddRegion` — which is what
leaves a queue full.

The nine cases are the queue bound, the block and what a logout does to both:
150 requests fill the queue with nothing blocked, the 151st is dropped and sets
the block, a blocked agent does not block another, an expired block releases the
agent only when its queue has drained, the "ugly slow expire spammers" pass
(936-953) has its `break` inside the `foreach` and so examines the first blocked
key only, and the two `client-logged-out` cases split the logout by whether the
30 seconds have run out. `bound` names the 150 the C# literal holds and
`bound_proved_by` names the two cases that bracket it; `spam_block_ms` is
`SPAMBLOCKTIMEms` read off the module by reflection, not typed.

The two logout cases are the pair that matters, because `ClientLoggedOut`
(330-340) removes `m_rootAgents` and `m_mapBlockRequests` and leaves
`spamBlocked` alone, and what a later request does then depends entirely on the
deadline:

| case | deadline at the request | recorded | what it proves |
| --- | --- | --- | --- |
| `client-logged-out` | run out | `removed` `{queued 0, blocked true, expired true}`, `after` `{queued 1, blocked false, expired false}`, the request stored | 923-929 releases an expired block whose queue is empty, and the request is then answered |
| `client-logged-out-live` | not run out | `removed` and `refused` both `{queued 0, blocked true, expired false}`, `deadline_moved false`, no request stored | 921-931 reads `spamBlocked` before it reaches the queue at 969-974 and returns at 931, so the block outlives the logout and the deadline does not move |

Nothing here records a wall-clock-derived number. A deadline is recorded as the
boolean `expired`, whether a refusal moved it as the boolean `deadline_moved`
(compared inside the oracle and discarded), and the block length as the pin's
own constant, because a remaining count of milliseconds moves between two reads
and would put a different digest in the file on every run.

## Replaying it

`world_map::tests` in `crates/ferroan-client/src/world_map/tests.rs` replays
`blocks.json` and `queue.json`: every recorded datagram byte for byte, every
recorded row through the copy, every recorded queue state through the port's own
decision, and both digests. `grid::tests::region_range_reads_the_recorded_envelope`
in `crates/ferroan-region/src/grid.rs` serves the recorded XML to a real
`GridClient` over a local socket and compares both the form posted and the rows
read back. `circuit::regression_tests::a_map_block_request_is_answered_by_the_region_worker`
in `crates/ferroan-client/src/circuit_tests.rs` sends a real `MapBlockRequest`
through a real circuit and reads the `MapBlockReply` datagrams back off the Land
category.

A region name, a cell and an access all come from the grid service, so the
oracle needs a reference checkout with the history Nerdbank.GitVersioning can
walk. The shared depth-1 checkout at `~/Git/reference` cannot; point
`FERROAN_REF` at a full clone, as `tools/inventory-oracle/README.md` describes.