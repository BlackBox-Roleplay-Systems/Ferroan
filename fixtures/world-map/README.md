# World-map fixtures

`blocks.json`, `queue.json`, `layer.json`, `search.json` and `items.json` are the output of [the world-map oracle](../../tools/world-map-oracle/README.md) at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. `blocks-digest.txt`, `queue-digest.txt`, `layer-digest.txt`, `search-digest.txt` and `items-digest.txt` are the SHA-256 of each file, including its trailing newline. `cargo xtask world-map generate` writes all ten and `cargo xtask world-map verify` repeats the observations and compares them byte for byte.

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

## layer.json

The module's two HTTP surfaces and its four configuration keys, at Pin10.
Three sections run pinned code and one does not:

- `map_layer` runs `WorldMapModule.MapLayerRequest` (WorldMapModule.cs 284-295)
  for real, over the pin's own `OSHttpServer.HttpRequest` under an
  `OSHttpRequest` and an `OSHttpResponse` over the pin's own
  `OSHttpServer.HttpResponse` — the pair `OSHttpResponse(OSHttpRequest)` builds
  at 265-268 and `BaseHttpServer` builds at 565 and 591. `body` is
  `response.RawBuffer` read back off that response, so it is the byte array
  `LLSDHelpers.SerialiseLLSDReply` (LLSDHelpers.cs 39-53) wrote, and
  `body_sha256` is its digest: 354 bytes for the POST, and `e5a68dc3…`. The
  handler sets no content type, so `content_type_set` is null and
  `default_content_type` is `HttpResponse.DefaultContentType`
  (`OSHttpServer/HttpResponse.cs` 10, used at 262), which is what the pin's
  writer sends beside the body. Eight verbs run: POST answers 200 and the
  other seven — GET, PUT, HEAD, OPTIONS, a lower-case `post`, an empty one and
  one carrying no verb at all — answer 404 with no body, because the test at
  286 is ordinal and case-sensitive. `layer` and `agent_data` are read off the
  pinned objects by reflection, so a field the serializer drops is still
  visible here, and `random_path` records the *shape* of `"/" + UUID.Random()`
  (272) and not its value, which is a fresh UUID per agent and would move the
  digest on every run.
- `config` runs `WorldMapModule.Initialise` (138-154) over Nini's own reader,
  which is what `Util.GetConfigVarFromSections` (Util.cs 2154-2174) reads
  through, and reads the four fields back off the module afterwards. Twenty-four
  cases: the section order and its case sensitivity, the two throws Nini makes
  and which nothing in the pin catches, the unchecked multiply-by-1000 wrap at
  147, and ten that measure the readers' spelling tolerance rather than assume
  it. `thrown` is the exception's type name, or null when `Initialise` returned.
- `region_image` records the three decisions the method and its dispatcher make
  from state this oracle can stand up: `method_names`, the name `AddHandlers`
  (231-233) registers, computed with the pin's own `UUID.ToString()` and
  `String.Replace` over three region ids; `jpeg_gate`, `IsJpeg` (1242-1245) by
  reflection over six byte shapes; and `dispatch`, thirteen query strings read
  through the pin's own `OSHttpRequest` — `QueryString.Count`, `QueryFlags` and
  `QueryAsDictionary.TryGetValue("method", …)` — which is what
  `IndexPHPHandler.ProcessRequest` (BaseHttpServer.cs 2296-2345) reads.
  `OnHTTPGetMapImage` itself does not run: it reads `m_scene.RegionInfo`,
  `RegionSettings` and `AssetService`, and standing up a Scene is not this
  recording's subject, so `gate` cites its arms by line and says which of them
  need the scene.

| jpeg_gate bytes | `is_jpeg` | what it is |
| --- | --- | --- |
| `FFD8FFE000104A46494600` | true | a JPEG start-of-image marker and a JFIF header: the stored bytes are sent as they are (1180-1184) |
| `FFD8FF` | false | exactly three bytes: the length test at 1244 is `> 3` |
| `FFD8` | false | two bytes |
| (empty) | false | an empty buffer |
| `89504E470D0A1A0A` | false | a PNG signature: the pin decodes and re-encodes at 1185-1209, Ferroan answers the 404 |
| `FF4FFF51002C` | false | a JPEG 2000 codestream start: the same branch |

The gate is what is recorded, not the decode behind it. For each of the five
false rows the pin takes 1185-1209, and this recording does not measure the
outcome because that needs CoreJ2K and a scene; Ferroan answers the 404 for all
five, which is the pin's answer for every one whose decode fails, and differs
only for a tile that really decodes to a bitmap. No recorded shape is one. D8
does not allow Skia and the decode belongs to the map-drawing rows under
section 5 item 1, and P5.58 (Q674) stores JPEG, so a region Ferroan wrote never
reaches the branch. [docs/found/Q646.md](../../docs/found/Q646.md) records that
and the four other arms this row does not carry.

| dispatch query | `query_string_count` | `has_about_flag` | `has_method` | `cut_at_comma` | what the pin does |
| --- | --- | --- | --- | --- | --- |
| (none) | 0 | false | false | — | the redirect at 2305-2309 |
| `?` | 0 | false | false | — | the same redirect: `Uri.Query` is `"?"` and the collection is still empty |
| `?about` | 1 | true | false | — | the wiki redirect at 2310-2314 |
| `?method=<name>` | 1 | false | true | `<name>` | 200, the registered name |
| `?Method=<name>` | 1 | false | false | — | 404: the dictionary holds `Method`, so the read misses |
| `?METHOD=<name>` | 1 | false | false | — | 404, the same miss |
| `?method=<NAME>` | 1 | false | true | `<NAME>` | 404: the ordinal dictionary at BaseHttpServer.cs 108 holds the lower-case name |
| `?method=` | 1 | false | true | (empty) | 404 at 2315-2319 |
| `?method` | 1 | false | false | — | 404: the collection's key is empty and its value is `method` |
| `?method=%20` | 1 | false | true | (a space) | 404 at 2325-2329 |
| `?method=<name>,extra` | 1 | false | true | `<name>` | 200: the cut at 2321-2323 |
| `?method=,<name>` | 1 | false | true | `,<name>` | 404: a comma at index 0 is not cut |
| `?method=<name>&method=other` | 1 | false | true | `<name>` | 200: the collection comma-joins and the cut takes the first |


Three of those thirteen are the recorded divergence and ten agree. The two
redirects are live at the pin — `?about` leaves `QueryFlags` holding `about`,
and a request with no query and one carrying a bare `?` both leave a count of
0 — and Ferroan answers the 404 for all three, because both targets name a
domain outside the grid and carry no region state. The other ten are the cases
that could have differed and do not: the **key's** case (`BuildQueryDictionary`
at `OSHttpRequest.cs` 259-275 stores under the name as given, so `?Method=`
misses the read exactly as `ferroan_http`'s ordinal map does), the **value's**
case (the ordinal dictionary at `BaseHttpServer.cs` 108), a comma tail and a
leading comma, a blank and an all-space name, and a duplicated key, which the
pin comma-joins and cuts and Ferroan keeps first and finds no comma in.
`?method` with no value is the one that agrees for different reasons: the pin's
collection has no `method` key and 404s at 2315-2319, Ferroan's parser holds an
empty one and 404s at 2325-2329.

Nothing in `layer.json` is wall-clock-derived. The one value that moves between
two runs, the granted cap path, is recorded as its shape and not its value.

## search.json

`MapSearchModule.OnMapNameRequestHandler` (MapSearchModule.cs 96-163), the
handler the region runs for a viewer's `MapNameRequest` (Low 408), with its
`AddFinalBlock` (194-209) and its own `MapBlockFromGridRegion` (165-192) — the
copy `blocks.json` already records for every flag, from the identical method on
`WorldMapModule` — and `LLClientView.HandleMapNameRequest` (LLClientView.cs
10700-10707), the decode the packet's name field goes through before the
handler sees it. The grid service is a harness double whose `GetRegionsByName`
answers the case's rows and records the call, and whose every other interface
member records and throws, so a handler that reached one fails the recording
(`unexpected` is empty for all thirty-one cases). The handler runs on a real
`LLClientView` under a real client, as `blocks.json`'s datagrams do, and its
`SendAlertMessage` (3186-3192) and `SendAgentAlertMessage` (3232-3243) put the
two alerts on the Task category beside the blocks on Land; `land_category` and
`task_category` name the two outbox indexes the datagrams are tagged with.

`cases` — 31 handler invocations. Each carries the searched name and its hex,
the flags, whether the client was active, what the double answered (`rows`,
`null`, `throws` or `absent`), the rows, the calls the double took — the scope,
the searched text and its hex, and the 20 (MapSearchModule.cs 122) — and the
datagrams the client sent, each tagged with its category.

- The five short-name cases answer the closing block and the alert and never
  ask the grid (104-113): `a` and `ab`, `ab#` and `a#`, and `🦊` — one astral
  character is two UTF-16 code units, so `Length < 3` holds where a byte count
  would read four and search it. `ab#` is the `EndsWith("#")` arm: three
  characters ending in `#` are short, and `abc#` below is four units, one
  past that arm, and long.
- The nineteen match cases reach the grid: one match under both flag values,
  the searched text replacing the region's name when the name carries one of
  `. ! + | : %` (118) and the flags are 2 and one region came back (140-141) —
  and not replacing it when either term fails, including `raw-flags` whose
  0x10002 the reply carries unmasked, unlike the block path's 0xffff;
  `🦊🦊`, four units, long where a character count would stop it; `abc#` at
  exactly four units and `abcd#` at five, both past the `#` arm and both with
  `#` absent from the IndexOfAny set; a non-ASCII search; twenty matches at
  the cap; twenty 200-character names, cutting the batch into seven
  datagrams the way `split-long-names` does; twenty-five rows to a request
  for twenty, the handler building a block for every row it is given because
  the cap is what it asks for and not what it filters; and one region above
  256 in both sizes, turning the Size block on for the whole batch.
- The seven guard cases are the rest, three of which answer with nothing:
  `flags == 2` with nothing back answers the modal agent alert (156-160) and
  `flags` 0 and 3 do not, the test being equality with 2; a null answer skips
  the loop (130) and alerts; a throwing service is swallowed by the handler's
  own catch (101, 162) and answers nothing, the call recorded before the throw;
  an inactive client is fetched for and then dropped (124-125); and a module
  with no grid service returns before anything (98-99).

`decode` — 4 `HandleMapNameRequest` runs over the packet's name field: the
terminated field, the unterminated one (10704 counts bytes, not NULs, so `Home`
loses its last character either way), a field of one NUL byte, and invalid
bytes, which `Util.UTF8.GetString` replaces. Each carries the captured name and
its hex and the flags the event carried. The empty field's arm — the region's
name — needs a scene the harness does not build; the circuit test witnesses it
against the region name the map holds.

`envelopes` — 13 `get_regions_by_name` exchanges, each with the `id` its test
keys on. The request and reply shapes are `GridServicesConnector.GetRegionsByName`
(373-419) and `GridServerPostHandler.GetRegionsByName` (371-412) rebuilt by
hand around the pinned `ServerUtils` functions and `GridRegion`'s dictionary
constructor, exactly as `blocks.json`'s range envelopes are: `NAME` and `MAX`
in place of the rectangle, `result["region" + i]` per region or
`result["result"] = "null"` for none, and the per-value read under the
connector's catch (384, 412-417). The twelve name cases carry each of the six
characters the handler's original-name test looks for plus a space and a
non-ASCII search, so the form the pin posts — `+` and `%` escaped, a space as
`+`, the UTF-8 bytes of `É` percent-encoded in lowercase — is the form a port
has to post; `refused-row` is the access-999 row the constructor throws on,
answering no regions at all; `empty-reply` is `ParseXmlResponse("")`, which the
connector's own length guard (400) never parses.

## items.json

One pinned method runs, and nothing else decides a value:
`LLClientView.SendMapItemReply` (LLClientView.cs 2037-2110), over a copy of the
harness `SendMapBlock` is captured through (`ItemCases.cs`). `grid_item_type`
comes first because the cases name its numbers.

- `grid_item_type` — `OpenMetaverse.GridItemType`'s nine numbers, read off the
  `OpenMetaverse.dll` the pin links (`UtopiaSkye.OpenMetaverse`, assembly
  version 1.2.0.0) by reflection and sorted by value. The enum is not in the
  Tranquillity source tree, so a constant copied into Rust by eye would be a
  number nothing witnesses; the five the module answers with nothing (2, 3, 4, 8
  and 9) and the gap at 5 are recorded here and nowhere else.
  `crates/ferroan-client/src/map_items.rs` compares its nine constants against
  this list.
- `cases` — fifteen. Each carries the agent, the flag word, the item type, the
  row count, the rows handed to the pin and the datagrams it wrote, every
  datagram as its length and its whole hex. Twenty datagrams in all.
  - `empty` — zero rows and **zero datagrams**. `if (count > 0)` (2103) means a
    region with no green dots and no land for sale answers a `MapItemRequest`
    with silence rather than with an empty reply, and the recording shows the
    silence.
  - `one-green-dot`, `type-agent-locations` — the pin's own row shape,
    `UUID.Zero` for the id and a 32-character hash for the name
    (WorldMapModule.cs 445-452).
  - `empty-name` — `Util.osUTF8Getbytes` returns 0 on an empty source
    (Util.cs 2976-2977), so the length byte is 0 and no terminator follows.
  - `long-name` (300 `a`) and `multibyte-name` (200 `é`) — the name field's two
    bounds: 254 UTF-16 code units on the source side (2994) and 254 bytes on the
    destination side, with the terminator counted inside the returned length.
    Both fill the field to 255 and make a 288-byte row, and the multibyte one
    does it because the guard is `dst + 1 >= dstend` (3015-3016), which reserves
    one byte and not one whole character. A port that stopped on a character
    boundary would write 252 and a 321-byte datagram; these two rows tell the two
    apart.
  - `arm-cut` (33 rows of 35 bytes), `arm-boundary` (five rows of 226),
    `carry-long-row` (six rows of 288) and `many-short` (60 rows of 38 bytes) —
    the cut. The arm is `MAXPAYLOAD - pos`, charged once per datagram and not
    once per row (2054, 2097), so a datagram ends below 1165 rather than below
    1200: 32 rows and then a cut; the fifth row landing on 1165 exactly and so
    not taken, the four before it leaving at 939 and the crossing one alone at
    261; three, then two and then one, the second datagram re-armed at 877
    because the carried row now sits inside it; and 29, 28 and 3. The row that
    crosses is copied to the head of the next datagram (2084-2085), and every
    row's own id, x, y and the two extras are distinct, so a recording that
    dropped or reordered one cannot read the same.

    The last two cases are sized to land on a boundary the other two cannot
    reach. 35- and 38-byte rows pass 1165 and 1166 alike without touching
    either, so a header read as 34 arms one byte high and cuts `arm-cut` and
    `many-short` at the same row; `arm-boundary`'s 226-byte rows put the fifth
    at `35 + 5 × 226` = 1165 exactly, and the test is `pos < capacity` (2075),
    so it is not taken and the two read 939 and 261 against a single datagram of
    exactly the arm's own length. And at five rows `carry-long-row` leaves as two
    datagrams whether the carried row is charged to the next position or not,
    because arms 877 and 1165 differ only past 611 bytes; six leave as three and
    witness the re-arm.
  - `extremes` — `x` at `uint.MaxValue`, `Extra` at `int.MinValue` and `Extra2`
    at `-1`, so the unsigned and the signed words (2064-2068) are each witnessed
    at an end.
  - `raw-flags` — the flag word `0xFFFFFFFF`. `SendMapItemReply` writes it raw
    (2045); the low-16-bit cut is the caller's, taken at WorldMapModule.cs 866
    and again on a cached answer's re-send at 676.
  - `type-telehub`, `type-land-for-sale`, `type-adult-land-for-sale` — the type
    is echoed from the call, and the pin's own callers do not always send the
    type the request asked for: green dots go out as 6 and a telehub as 1 (567,
    584), and land for sale as 7 or 10 by maturity (590-592, sent at 625).

The comparison starts at byte 6, the message id: `SendMapItemReply` writes
nothing before it, and bytes 0 to 5 are the LLUDP header the send path stamps.
The test asserts byte 0 is reliable and byte 5 is empty rather than leaning on
the sequence number, which is this circuit's own and not the pin's.

## Replaying it

`map_items::tests` in `crates/ferroan-client/src/map_items/tests.rs` replays
`items.json`: all twenty datagrams byte for byte from the message id on, the
empty case's silence, `arm-cut`'s two datagrams read off the recording's own
length and count bytes rather than computed here, and the nine item-type
constants against the enum the recording read off the assembly.

`world_map::tests` in `crates/ferroan-client/src/world_map/tests.rs` replays
the other four files: every recorded datagram byte for byte, every recorded row
through the copy, every recorded queue state through the port's own decision,
every recorded search through `name_replies_for` — its datagrams, its alerts
and the call its source took — every recorded decode through `search_name`,
and all four digests. `grid::tests::region_range_reads_the_recorded_envelope`
and `grid::tests::regions_by_name_reads_the_recorded_envelopes` in
`crates/ferroan-region/src/grid.rs` serve the recorded XML to a real
`GridClient` over a local socket and compare both the form posted and the rows
read back; `a_recorded_range_is_posted_and_answered_through_the_trait` and
`a_recorded_search_is_posted_and_answered_through_the_trait` in
`crates/ferroan-region/src/world_map.rs` post a recorded envelope through the
trait the worker calls.
`circuit::regression_tests::a_map_block_request_is_answered_by_the_region_worker`,
`a_map_name_request_is_answered_by_the_region_worker` and
`the_search_alerts_ride_the_task_queue_as_the_pin_wrote_them` in
`crates/ferroan-client/src/circuit_tests.rs` send real `MapBlockRequest` and
`MapNameRequest` packets through a real circuit and read the replies and the
two alerts back off the Land and Task queues, compared against the recordings.
`config::tests::the_world_map_keys_match_the_pinned_reading_of_every_recorded_case`
in `crates/ferroan-region/src/config.rs` feeds each recorded `ini` through
`RegionConfig::from_configs` and compares the four resolved values or the
refusal, and `a_refused_map_value_stops_the_start_behind_a_good_startup_one`
covers the section order the walk makes. `crates/ferroan-region/tests/world_map_endpoints.rs`
drives both HTTP surfaces over a real listener: the capability through a real
`CapsRegistry` over the grant set `caps_policy::cap_grants` builds, comparing
the body and its digest with the recording, and the method through the
`/index.php` route against a stand-in asset service that counts its reads, so
the one-entry cache is observable.

A region name, a cell and an access all come from the grid service, so the
oracle needs a reference checkout with the history Nerdbank.GitVersioning can
walk. The shared checkout at `~/Git/reference` is itself shallow
(`git rev-parse --is-shallow-repository` answers `true`), and `checkout_pin`
fetches only the one pin commit when it is missing
(`xtask/src/oracle_reference.rs` 185-208), so a clone it makes from there stays
shallow and the build dies on "Shallow clone lacks the objects required to
calculate version height". Pointing `FERROAN_REF` at another directory only
helps if that directory holds a full clone. What worked here was to unshallow
the task's own clone after `prepare` had made it, which `checkout_pin` then
reuses because it clones only when `.git` is absent:

```sh
git -C .scratch/oracle-sources/OpenSim-Tranquillity remote add github \
  https://github.com/OpenSim-NGC/OpenSim-Tranquillity
git -C .scratch/oracle-sources/OpenSim-Tranquillity fetch --unshallow github
```

The clone is 36,387 commits afterwards and `generate` and `verify` both run.
This touches nothing shared: the remote and the objects go into this worktree's
`.scratch/`, and the reference checkout stays read-only.