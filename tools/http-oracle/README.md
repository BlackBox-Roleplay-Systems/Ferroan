# HTTP oracle

A small C# program that calls Tranquillity `ServerUtils.ParseQueryString`, `BuildQueryString`, `BuildXmlResponse` and `ParseXmlResponse`, and writes what those methods return.

`ServerUtils.cs` is not copied into this repository. The program references `OpenSim.Server.Base` in the read-only checkout named by `FERROAN_REF` (default `~/Git/reference`). Build output goes under the Ferroan worktree's `.scratch/http-oracle/`, via `UseArtifactsOutput`.

```sh
cargo xtask http generate
cargo xtask http verify
cargo xtask http status-generate
cargo xtask http status-verify
cargo xtask http auth-generate
cargo xtask http auth-verify
cargo xtask http estate-generate
cargo xtask http estate-verify
cargo xtask http map-generate
cargo xtask http map-verify
cargo xtask http move-reply-generate
cargo xtask http move-reply-verify
```

The auth commands call Pin8's authorization and authentication handlers and its web-key service with an isolated data plugin. See the [authentication edge fixtures](../../fixtures/auth-edges/README.md).

The estate commands construct the pin's real `EstateSimpleRequestHandler` over an `EstateModule` with an empty scene list — the construction `EstateModule.Initialise` ends with — and record the status, the closed connection and the exact reply bytes each body answers under each configured token. They also write a second file, `teleport-flags.json`: the pin's compiled `OpenSim.Framework.Constants.TeleportFlags` read by reflection, every member's name and value. That recording is what measures the flag byte of the pre-start the handler's two home methods send (`SendTeleportStart(16)`, `EstateRequestHandler.cs` 162 and 196, assigned unchanged by `LLClientView.SendTeleportStart` 2299–2307), so the Rust side binds its constant to a measurement of the pin's enum instead of to a comment. See the [estate handler fixtures](../../fixtures/estate-handler/README.md).

The status commands also capture Pin8 simulation transfer fields and neighbour refusal reasons in `simulation-transfer.json`.

The map commands call the unmodified pinned `MapImageServicesConnector.AddMapTile` against a loopback responder that injects the reply and captures the request, so what is recorded is the wire the region's map upload actually puts on the network and the only two answers the pin's own `MapServerPostHandler` ever writes, plus the shapes a non-Tranquillity or half-written map service can send. Each case records the request bytes, what the pin's own `ServerUtils.ParseQueryString` recovers from them, the bytes `Convert.FromBase64String` gives the `DATA` term, the injected status and body, and the connector's `bool` and `out string reason`. Every case runs twice and must produce the same JSON. `MapImageServicesConnector.GetMapTile` is `throw new Exception("GetMapTile method not Implemented")` at Pin10 line 226, so the connector records no fetch; `MapServiceCases.cs` records the fetch from the pin's map image **service** instead, constructing the unmodified `MapImageService` over a temporary `TilesStoragePath`, posting the tile Ferroan's own production worker drew, and fetching `map-1-0-0-objects.jpg` back with both sides decoded and censused for the prim. That is the one suite here that references a service project and needs two packages the others do not — `nini-core`, for the `IConfigSource` the service's constructor reads its storage path from, and `SkiaSharp.NativeAssets.Linux`, for the native decoder `AddMapTile` and `GetMapTile` call — each justified in the project file beside it. The fetch is the service's and is not lane H's Q30. See the [map-upload fixtures](../../fixtures/map-upload/README.md) and [docs/found/Q675.md](../../docs/found/Q675.md).

The move-reply commands call the unmodified pinned `XInventoryServicesConnector` against a loopback responder that injects one reply at status 200 and captures the request, recording what `MoveItems` and `GetItem` return or throw for nine bodies, six over the move and three over the read-back: the truncated `<ServerResponse><RESULT>` that makes `ServerUtils.ParseXmlResponse(Stream)` raise, a valid `False` and a valid `True`, a document with no `ServerResponse` element, plain text with a bare `&` — the shape a service's error page has — and that truncated body served chunked; the read-back's three are the truncated body, the valid `False` and the chunked one. Every case runs twice and must produce the same JSON. Framing is a field of the case and not only of the responder: the responder writes either a `Content-Length` or `Transfer-Encoding: chunked` with no length, because `MakePostDicRequest` tests the header at 838 before it reads the body, so the truncated body served chunked is a refusal where served with a length it is a throw. This is the suite Q854's fix is measured by: `MoveItems` catches nothing and rethrows at 847, `GetItem` catches at 550–555 and answers null, and the two answers are not the same observable. See the [inventory move reply fixtures](../../fixtures/inventory-move-reply/README.md) and [the oracle entry](../../docs/testing/oracles/inventory-move-reply.md).

The `generate` and `verify` actions also record a second reading of every `xml-stream-*` input. `ServerUtils` has two `ParseXmlResponse` overloads and they do not answer the same for the same bytes — the `string` one (509–526) catches at 520 and returns `[]` at 525, the `Stream` one (537–545) has no `catch` — so each of those files carries both readings side by side, and `crates/ferroan-http/tests/oracle_fixtures.rs` compares Ferroan's two ports to them. Twenty-three inputs, chosen to find where `ReadToFollowing`'s forward scan stops throwing rather than where a document stops being well formed. The last six are Q854's independent review's first finding, which measured the bound from the other side: `&` that opens nothing resolvable raises from each of the three positions the scan reads text past — with no root at all, before the root, and between two children of the root — and so does `]]>`, which is never character data outside a CDATA section, while `&amp;` and `&#65;` are character data once resolved and both overloads read the document past them to the root.

The [Linux live workflow](../../.github/workflows/live.yml) runs `cargo xtask http verify`, `status-verify`, `auth-verify`, `estate-verify`, `map-verify` and `move-reply-verify` in its "Verify the services, grid and protocol oracles" step. Ordinary CI runs the Rust tests comparing `ferroan-http` with the committed files, the estate tests with both committed fixture files, and the map-upload fixture test with the committed cases.

`status-generate` and `status-verify` call the pinned Grid, Presence and GridUser connector methods against a loopback responder. The responder injects HTTP 200, 201, 302 without a `Location`, and 500, each with valid-looking success XML. Each case runs twice and must produce the same request and connector result. The build uses the task-owned clone under `.scratch/oracle-sources`, the same clone as `http verify`, and does not write into the read-only reference checkout. The fixtures are [fixtures/http-status](../../fixtures/http-status/README.md).
