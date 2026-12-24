# Hypergrid baselines

Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` replies for the hypergrid surfaces, recorded from two grids of the harness's own that link to each other both ways. `cargo xtask live hg-pair` starts the pair, probes it and writes [baselines.json](baselines.json); the same command without `--write` records afresh and compares against the committed file, reporting the first difference. `--write` re-records and nothing else.

| File | What it carries |
| --- | --- |
| [baselines.json](baselines.json) | the pin, the suite name, the run's eight port tokens, and one entry per grid: its identity, the `ini` projection Ferroan reads, its replayable steps, its gatekeeper probes, its console operations and its `regions` dump |

The recording needs the pinned C# reference checkout (`FERROAN_REF`), the Linux host, the Docker daemon and the schema server's MySQL container (`cargo xtask schema servers`), because SQLite has no `IRegionData` and a hyperlink row only exists in a store that persists. It starts four processes — two HG Robust and two regions — and nothing else; the plain first grid does not start and no other run form starts more than it did before.

## The two grids

| | grid a | grid b |
| --- | --- | --- |
| label | `pair grid a` | `pair grid b` |
| grid name / nick | `Ferroan HG Grid` / `ferroan-hg` | `Ferroan HG Partner Grid` / `ferroan-hg-partner` |
| region | `Ferroan HG` at 1002,1000 | `Ferroan HG Partner` at 1004,1000 |
| region UUID | `9f2c6a81-3d47-4e59-b862-1c7f0a95e2d4` | `b7d4e2f9-5c18-4a63-9e07-2f8b1d64a3c5` |
| estate owner | `2a8e5c93-6b14-4f7d-9c05-8e3b62a1f947` | `5f3a9c21-8d74-4b0e-a6c8-1e97b4d2f830` |
| Robust public / private, region port | `9010` / `9011`, `9012` | `9013` / `9014`, `9015` |

Grid a is the second grid's own identity from the `grid_hg.rs` template, relabelled for the pair; grid b is the partner the template does not carry. Every port in the file is one of those eight fixed tokens — `9016` is the listener that accepts and never answers, `9017` the port nothing listens on — so a recording taken under any `FERROAN_LIVE_PORT_BASE` carries the same bytes.

Each grid's `ini` is the projection Ferroan reads, six entries: `[HeloService] Handlers = opensim-robust` (the section `ferroan-robust`'s own `/helo` switch is; C# switches on the `[ServiceList]` entry alone), `[GridInfoService] login` with its trailing slash and `gridname`/`gridnick`, and `[Hypergrid] HomeURI`/`GatekeeperURI` without one. The replay test builds its config from these six entries and no ini parsing sits between the recording and the router.

## What the steps carry

Seven steps per grid replay in `crates/ferroan-robust/tests/hg_baseline.rs` against the mount `ferroan-robust` serves — `mount_root_and_status`, the merged root dispatch beside `status_router`, since `/` has one owner and `status_router` mounts no route for it — each comparing the status, the content type, the `Connection`, the CORS and `X-Handlers-Provided` headers and the reply bytes:

| Step | The pin's answer |
| --- | --- |
| `helo get` | `200`, `text/html;charset=UTF-8`, `Connection: close`, `X-Handlers-Provided: opensim-robust`, empty body (`HeloServerConnector.cs` 48-78) |
| `helo head` | the same `200` and the same headers, empty body |
| `helo post` | `405`, the same content type and no `X-Handlers-Provided` — the handler returns before adding it |
| `grid info xml` | `200`, `application/xml`, six members in the dictionary's insertion order — `platform`, `login`, `gridname`, `gridnick`, `home`, `gatekeeper`; 233 bytes for a, 249 for b |
| `grid info json` | `200`, `application/json`, the same six keys; 176 bytes for a, 192 for b |
| `the grid info call` | `POST /` with an XML-RPC `get_grid_info`, `200`, `text/xml`, `Access-Control-Allow-Origin: *`, 646 bytes for a and 662 for b |
| `a body that is not xml rpc` | `POST /` with `<not-a-methodCall>`, `404`, empty body |

The `regions` table's own handle is `UIntsToLong(locX, locY)`: `1101710651287552` for grid a's region at 256512,256000 and `1103909674543104` for grid b's at 257024,256000. A hyperlink row's handle is its own link position's, `1099511628032000` at 256000,256000.

## What the file records and the test does not replay

`gatekeeper` carries the three `link_region` probes the pair's own gatekeeper answers. The known name returns `result True` with the region's handle, UUID and the `region_image` URL its region serves a 256×256 JPEG at (`http://127.0.0.1:9012/index.php?method=regionImage9f2c6a813d474e59b8621c7f0a95e2d4` for a), 799 bytes for a and 807 for b. The unknown name returns `result False` with `external_name` the gatekeeper URI and the requested name, `handle` `0`, the zero UUID and an empty `region_image`, 700 bytes; the empty name returns the same shape with `external_name` the gatekeeper URI and no name after it, 685 bytes.

`console` carries the five `link-region` operations the pair runs, each with the text its console printed and the band its wall time fell in. Grid a runs four: to the partner by an unknown name (`Failed to link region: Remote region could not be found`, `immediate`), to the listener that never answers (`Failed to link region: Error contacting remote server`, `caller-timeout`), to a port nothing listens on (the same text, `immediate`) and to the partner's region (`Hyperlink established`, `immediate`); grid b runs the last one back. A band is a measurement, not a label: `immediate` is under five seconds, `caller-timeout` is at least nine, the connector's own ten-second `HttpClient` (`GatekeeperServiceConnector.cs` 98) against a listener that never answers. A connection refused on loopback never reaches that timeout, which is why the dead port is `immediate` and the stall is not.

`regions` carries each grid's whole `regions` table after the links: two rows per grid, the grid's own and the hyperlink the console wrote, in `ORDER BY uuid`. The own row carries `flags` 4 (`RegionOnline`), `access` 13, `last_seen` `clock`, the estate owner as `owner_uuid` and its region port as both `serverPort` and `serverHttpPort`. The hyperlink row carries `flags` 524 (`Hyperlink + NoDirectLogin + RegionOnline`), `access` 0, `last_seen` `zero`, the zero `owner_uuid`, `serverPort` 0, `serverHttpPort` the remote grid's public port, `regionName` the remote gatekeeper URI with the remote region's name appended and `regionSecret` the remote region's handle as text — the values `HypergridLinker.TryCreateLinkImpl` writes (`HypergridLinker.cs` 231-234, 407-410).

The file also records the pin's quirk rather than resolving it: `GatekeeperServiceConnector.LinkRegion` returns `true` on a false `result` (`GatekeeperServiceConnector.cs` 118-158), so an unknown name fails the caller's zero-UUID check and prints `Remote region could not be found`, and the responder's own reason never crosses the wire — `HypergridHandlers.LinkRegionRequest` drops the `reason` out-parameter (`HypergridHandlers.cs` 132-139). Q37a2 judges whether either is a bug.

## The four folds

A second run reproduces this file byte for byte, so the recording folds four things:

* **Port tokens.** Every maximal decimal digit run in the recorded text that equals one of the eight ports becomes that port's token. A run directly after a `-` is never replaced: the sentinel UUID `m_HGMapImage` carries `1111` and `9999` sections (`GatekeeperServiceConnector.cs` 49), and a port base whose slot lands on either number must not corrupt them.
* **Member order.** The XML-RPC replies' struct members ride in ordinal key order with their values verbatim — the rule [fixtures/grid/gridinfo.json](../grid/gridinfo.json) already carries, because the live order is a `Hashtable`'s and changes every process (`HypergridHandlers.cs` 132-139). Ferroan's `serialize_reply` sorts the same way, so the comparison is on the bytes either way.
* **The dump's per-process columns.** `last_seen` folds with the same `IF(last_seen = 0, 'zero', 'clock')` the `grid_compare.rs` dump carries, the two sides stamping it a moment apart. `regionSecret` folds to `random-uuid` where the pin drew one (`RegionInfo.cs` 57, `UUID.Random()` per process) and stays as written where it is the remote handle; `regionMapTexture` folds to `random-uuid` for the map tile the region stores under `UUID.Random()` (`WorldMapModule.cs` 1610) and for the tile `GetMapImage` stores after a download that succeeds at this pin, while the `m_HGMapImage` sentinel and the zero UUID stay named because they are behaviours and not values.
* **Headers.** `Date` and `Keep-Alive` are per-run and `Server` is the web server's own, so a step records the status, the content type, the `Connection`, the CORS and `X-Handlers-Provided` headers and the reply bytes, and nothing else.

Every read is bounded before it allocates: a probe reply at `live.hg-reply-bytes` (1 MiB), a dump at `live.hg-dump-bytes` (4 MiB), the console log at `live.hg-log-bytes` (32 MiB) and this file at 1 MiB. Each of the three bounds with a registered id refuses through `ferroan_diag` under its own; this file's read goes through `grid_capture.rs`'s shared `bounded`, whose refusal names the path and its limit and carries no id, the fixture being a committed file rather than a size that comes from outside.

## Replaying

`crates/ferroan-robust/tests/hg_baseline.rs` replays the ten route steps and the four XML-RPC calls — the surfaces P0.12 and Q29e put in Ferroan — from each grid's `ini` projection on a real listener, and requires the fixture to name the pin `ferroan_http::REFERENCE_TRANQUILLITY_REVISION` builds. The gatekeeper probes, the console operations and the dumps are the pin's own C# behaviour; Ferroan serves no gatekeeper at this pin, and Q37b1/Q37b2 replay them when the gatekeeper surface is ported.