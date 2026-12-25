# Map upload

`<case>.json` is the output of [the HTTP oracle's map commands](../../tools/http-oracle/README.md) at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, one file per case and no shared file to conflict on, the way [D-Q790](../../docs/decisions/D-Q790-docs-one-file-per-entry.md) split the shared Markdown lists. `manifest.txt` carries the format, the revision, one line naming what was run and the seventeen case names in the oracle's emission order; `cargo xtask http map-verify` recomputes every file from the pin and compares each one byte for byte. Two subfolders sit beside them and hold the fetch half of the round trip: `tiles/`, the tile the service is given, and `service/`, what the service answered. `the_folder_holds_exactly_the_manifest` reads this folder's `.json` names non-recursively, so the subfolders are invisible to it and the seventeen case names stay the manifest's.

Each case runs the unmodified pinned `MapImageServicesConnector.AddMapTile` (148–222) against a loopback responder, and the responder runs the pin's own `ServerUtils.ParseQueryString` and `Convert.FromBase64String` over the body it captured. So a file records both ends of one post: what the connector put on the wire, read back the way the C# map service reads it, and what the connector made of the reply the responder injected. Every case runs twice and the two runs must produce the same JSON, so a case that depends on port order or on the responder's timing does not record.

Each file has four objects:

- `sent` — the arguments the case gave the connector: `x`, `y`, `scope`, `tile_length` and `tile_sha256` of the tile bytes. The digest is of the input tile, so a case can be recognised without carrying 256 bytes of it.
- `request` — what the responder captured: `method`, `path`, `content_type`, the urlencoded `body`, its `body_bytes`, `read_back` (the five fields `ParseQueryString` recovered, `null` for one the body did not carry) and `decoded` (`length` and `sha256` of the bytes `Convert.FromBase64String` gave the `DATA` term, absent when the body carried no `DATA`).
- `injected_response` — `status`, `content_type` and the `body` the responder wrote back.
- `outcome` — the connector's `bool` as `accepted` and its `out string reason` as `reason`.

The seventeen cases are the connector's own branches, in five groups.

## The request side

- `scope-success` — the scoped post (`scopeID.IsNotZero()` true at 154), so the five-key dictionary at 156: `X`, `Y`, `SCOPE`, `TYPE=image/jpeg` and `DATA`. The reply is `Util.sucessResultSuccess` (Util.cs 778), the first of the two shapes `MapServerPostHandler.ProcessRequest` (MapAddServerConnector.cs 99–183) ever writes, and the connector accepts it at 195. The tile is four bytes `FB FF BF 00`, so its base64 carries `+`, `/` and `=` — the three characters `BuildQueryString` escapes and the only three a JPEG's base64 can hold.
- `noscope-success` — the same post with `UUID.Zero`, which takes the four-key dictionary at 169 and leaves `SCOPE` out of the body; `read_back.SCOPE` records `null`, which is what a service that reads the field as optional sees.
- `sweep-escape` — every byte value 0 to 255 in the tile, which reaches all four base64 alphabet groups and every escape the encoder can produce: 444 body bytes against `scope-success`'s 100. This is the case a Rust test compares a real 256×256 JPEG's `DATA` term against, and the one that would catch an encoder escaping a character `+`, `/` or `=` is not.
- `unpadded` — a three-byte tile, whose base64 has no `=` padding while still carrying `+` and `/`. The padding and the two data escapes are separate branches of the encoder and this separates them.
- `negative-loc` — `X=-1`, `Y=-256`: a region location west or south of the origin. `x.ToString()` at 159 and 172 keeps the sign and the post carries it, so the refusal a real service gives for a cell that does not exist is the service's and not the connector's.
- `int-extremes` — `X=int.MaxValue`, `Y=int.MinValue`, the two ends of the `int` a region location is narrowed to at `MapImageServiceModule.ConvertAndUploadMaptile` 307. The connector formats both and posts; nothing on the request side bounds them.

## The reply side, the pin's own two shapes

- `failure-message` — `Util.ResultFailureMessage("Region not found at given coordinates")` (Util.cs 782), the second shape the handler writes and the one its "Region not found" branch (MapAddServerConnector.cs 163) sends. The connector takes 196, sets `reason` from `Message` at 198 and refuses at 200.
- `failure-empty-message` — the same helper over the empty string. `ScanXmlResponse` stores `""` for both `<X></X>` and `<X />`, so `TryGetValue("Message")` at 198 is true and `reason` is `""` — indistinguishable from every refusal that never sets it. [docs/found/Q675.md](../../docs/found/Q675.md) records that.
- `failure-uppercase` — `<Result>FAILURE</Result>` with a `Message`, hand-written in the pin's own declaration spelling so the only difference from `failure-message` is the case of the word. Both `Equals` calls at 194 and 196 are `StringComparison.InvariantCultureIgnoreCase`, so it takes the same branch and carries the same reason.

## The reply side, a `Result` the connector does not recognise

- `result-uppercase` — `<Result>SUCCESS</Result>`, accepted at 195 for the same reason `failure-uppercase` is refused at 196: the comparison ignores case.
- `result-padded` — `<Result> success </Result>`. `ParseXmlResponse`'s reader is built with `IgnoreWhitespace` (ServerUtils.cs 495–507), which skips the whitespace *between* nodes and does not trim an element's text, so the value keeps its spaces, neither `Equals` matches and the connector refuses at 203 with an empty `reason`.
- `result-empty` — `<Result></Result>`. `resultobj as string` at 188 gives `""`, `IsNullOrEmpty` at 189 takes it and the connector refuses at 192.
- `result-unknown` — `<Result>Maybe</Result>`. Present, non-empty, neither word: 202's debug line and the refusal at 203.

## The reply side, nothing to read

- `result-absent` — `<ServerResponse><Other>something</Other></ServerResponse>`, a well-formed envelope with no `Result`. `TryGetValue` at 186 is false, so the connector falls out of both blocks past the `else` at 206 and refuses at 221. None of the five debug lines fires on this path; only the `finally`'s timing line at 219 does.
- `reply-no-envelope` — `<Result>Success</Result>` with no declaration and no `ServerResponse` element. `ParseXmlResponse` (ServerUtils.cs 509–526) reads to a `ServerResponse` element before `ScanXmlResponse` reads its children, so a reply that has none parses to an empty dictionary however well formed the rest of it is: the same refusal at 221 and the same five silent lines. A hand-written reply that forgets the envelope is therefore not a success the connector missed, and six cases once collapsed into this one observable until each carried the envelope.
- `reply-empty` — the empty body. `string.IsNullOrEmpty(reply)` at 183 takes the `else` at 206, whose debug line at 208 reads "reply data does not contain result field" — a message about the wrong condition, since what it actually reports is an empty or null reply. Recorded as a Tranquillity bug rather than fixed.
- `status-500` — HTTP 500 with an otherwise valid success body. The connector refuses; which of its paths that is — the `catch` at 211 or an empty reply — the recording cannot say, because `MakeRequest`'s failure mode is not in the reply.

## What the recording does not witness

The connector's five debug lines in `AddMapTile` are 191, 199, 202, 208 and 213, and only 199 writes anything the caller can see: the `out string reason`. So for every case but the two `failure-message` rows the fixture witnesses that the connector refused and carries the pin's empty reason, and not which line it took. `the_reply_shapes_answer_as_the_pin_does` in [crates/ferroan-region/src/map_upload.rs](../../crates/ferroan-region/src/map_upload.rs) carries the branch each reply takes from the source instead of from the recording, and the Rust side's own reason text is compared only where the pin has one.

## The service round trip

`MapImageServicesConnector.GetMapTile` is `throw new Exception("GetMapTile method not Implemented")` at Pin10 line 226, so the fetch is not the region connector's: it is the pin's own map image **service** — `MapImageService.AddMapTile`/`GetMapTile` (`MapImageService.cs` 97–151, 178–210), served on `GET /map` by `MapGetServerConnector` (`MapGetServerConnector.cs` 78, 125) — which is in the pin at Pin10 `7dbaf74dd6` and is not lane H's Q30 (P1.7 is Ferroan's own Rust map service, on a branch not on `origin`).

`tiles/ferroan-prim-256.jpg` is that service's input: one 256 by 256 tile at JPEG quality 95, drawn by Ferroan's own production path for the region the row's evidence names and carrying its one visible prim, written by the ignored test `write_the_committed_tile_input` in `crates/ferroan-region/tests/map_upload_fixtures.rs`. `tiles/ferroan-prim-256.json` is the input beside it — the tile's length and SHA-256, the prim's dot colour and the per-channel census tolerance — and the oracle re-digests the bytes against it before it posts, so a tile edited without its input fails instead of recording a round trip of something else.

`service/round-trip.json` is the one trip. The service is constructed over a temporary `TilesStoragePath` under the system temp directory, which the case deletes; `AddMapTile(0, 0, tile, scope, out reason)` takes the tile in and records `accepted` and `reason`; `GetMapTile("map-1-0-0-objects.jpg", scope, out format)` hands it back; and a second fetch under a file name no tile was posted under records the comparison against the ocean `WaterJPEG`, which is the control that makes `is_water_jpeg: false` mean something rather than nothing. Both sides carry their length, SHA-256 and decoded size, and with them `pixels.posted` and `pixels.fetched`: how many pixels of the decoded bitmap fall within `tolerance` per channel of `prim_colour`, and the box they fill. The box is the witness and not the count, because the pin re-encodes every tile it accepts at quality 80 (124) and the count erodes at the block's edges. The case runs twice and the two runs must produce the same JSON, and it neither sleeps past the `ZoomTileWorkQueue` fuse at 344 nor lists the storage directory, because that fuse hands the zoom tiles' generation to another thread and writes them into the same path ([docs/found/Q675.md](../../docs/found/Q675.md)).
