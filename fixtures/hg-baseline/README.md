# Hypergrid baselines

Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` replies for the hypergrid surfaces, recorded from two grids of the harness's own that link to each other both ways. `cargo xtask live hg-pair` starts the pair, probes it and writes [baselines.json](baselines.json); the same command without `--write` records afresh and compares against the committed file, reporting the first difference. `--write` re-records and nothing else. `cargo xtask live hg-cross` (Q37a1c) starts the same pair a second time with grid b built from another revision of the reference and writes [ngc12-baselines.json](ngc12-baselines.json); [the cross leg](#the-cross-leg-q37a1c) below carries what it changes.

| File | What it carries |
| --- | --- |
| [baselines.json](baselines.json) | the pin, the suite name, the run's eight port tokens, and one entry per grid: its identity, the `ini` projection Ferroan reads, its replayable steps, its gatekeeper probes, its console operations and its `regions` dump |
| [ngc12-baselines.json](ngc12-baselines.json) | the same document plus one field, `trees`, naming the revision each grid ran from. Everything else is equal to `baselines.json` field for field, which is the whole point of the file: the expected result of the cross leg is no difference |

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

Every read is bounded before it allocates: a probe reply at `live.hg-reply-bytes` (1 MiB), a dump at `live.hg-dump-bytes` (4 MiB), the console log at `live.hg-log-bytes` (32 MiB) and either fixture at 1 MiB. Each of the three bounds with a registered id refuses through `ferroan_diag` under its own; either fixture's read goes through `grid_capture.rs`'s shared `bounded`, whose refusal names the path and its limit and carries no id, the fixture being a committed file rather than a size that comes from outside.

## Replaying

`crates/ferroan-robust/tests/hg_baseline.rs` replays the ten route steps and the four XML-RPC calls — the surfaces P0.12 and Q29e put in Ferroan — from each grid's `ini` projection on a real listener, and requires the fixture to name the pin `ferroan_http::REFERENCE_TRANQUILLITY_REVISION` builds. The gatekeeper's `link_region` probes are the pin's own C# behaviour and Q37a2a replays them: `crates/ferroan-services/src/grid/gatekeeper/tests.rs` compares each grid's recorded replies against the port's document builders, and `crates/ferroan-robust/tests/gatekeeper_registration.rs` posts grid a's unknown-name request to the shipped binary and compares the reply's bytes. The console operations and the dumps stay unplayed for the rows that port them.

## The cross leg (Q37a1c)

`cargo xtask live hg-cross` starts the same two grids, on the same six port slots and through the same four folds, with grid b built from Tranquillity `release/v1.2` at `f45866755942cffe44697a1dd90bc3a9db854c72`. The maintainer named that revision on 23 December 2026 as "stable to test"; it is a revision of the same OpenSim-NGC/OpenSim-Tranquillity repository as the pin, carries no tag, and its `version.json` reads `1.2`. No stock OpenSimulator is involved and none is tested by this row, which [docs/REFERENCES.md](../../docs/REFERENCES.md) records as its own row. A recording taken under any `FERROAN_LIVE_PORT_BASE` therefore carries the same bytes as the pair's, port tokens and all, and the run form needs no port base of its own.

That revision does not compile with the SDK the host and CI both carry, so the harness builds it from a clone of its own under `.scratch/live/src-ngc12` — never the read-only reference checkout — with the pin's `sdk` stanza written over its `global.json` and nothing else in the clone changed. A witness asks git which paths differ and requires exactly that one file, on the cold path before publishing and again on the warm one, so a clone edited underneath a green stamp refuses instead of recording from it. [D-Q37a1c](../../docs/decisions/D-Q37a1c-ngc12-sdk-override.md) records the decision, what it does not do and when the override goes away; the stanza names which compiler may build the tree, is compiled into nothing and reaches no packet, schema, file format or wire behaviour, and both trees are published by the same `dotnet` on the same host. That is what makes the expected result **no difference** rather than a comparison with a tolerance: the files the three recorded surfaces live in are byte-identical at the two revisions, so any difference the run records is a finding and not a regeneration.

The comparison is asymmetric on purpose. `--write` records `ngc12-baselines.json` and nothing else, while a run without it always compares against `baselines.json`, the Pin10-to-Pin10 baseline, so the cross leg cannot re-record its way past a difference it found. `trees` is the one field that differs and it is checked in the direction the run needs rather than compared: grid a is the pin in both files, grid b is the revision here, and the pair's committed file is not rewritten to carry the field.

Because nothing reads `ngc12-baselines.json` back, that file is a record rather than a gate, and `the_committed_cross_fixture_is_the_committed_pair_fixture_plus_trees` is what keeps it honest: the two committed documents must be equal once the cross one's `trees` field is removed, so a pin move which re-records `baselines.json` and leaves this one behind is red at `cargo test` rather than silently stale. The replay test above reads `baselines.json` and not this file; the cross leg's value is the comparison and the record, and a replay of a second revision's answers would need a second set of expected replies, which this row does not claim.
