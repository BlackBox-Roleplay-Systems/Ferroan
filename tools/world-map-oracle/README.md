# World-map block oracle

`cargo xtask world-map generate` writes [fixtures/world-map](../../fixtures/world-map/README.md). `cargo xtask world-map verify` repeats the observations and checks both digests and the pin. The runner builds the pinned `OpenSim.Framework`, `OpenSim.Services.Interfaces`, `OpenSim.Region.Framework`, `OpenSim.Region.CoreModules`, `OpenSim.Region.ClientStack.LindenUDP`, `OpenSim.Server.Base` and `OpenSim.Tests.Common` from a clean scratch checkout at the revision in [REFERENCES.md](../../docs/REFERENCES.md). The reference checkout is not modified.

Four pinned methods run, and nothing else decides a value:

- `WorldMapModule.RequestMapBlocks` (WorldMapModule.cs 911-984) — the per-agent queue, the 150 bound and the 30 second block. It touches no scene, so it runs against the pin's own `TestClient` and the module's two private dictionaries are read back by reflection. The worker thread is never started, which is what leaves a queue full.
- `WorldMapModule.MapBlockFromGridRegion` (1110-1140) — one grid region copied into one `MapBlockData` for one flag.
- `LLClientView.SendMapBlock` (LLClientView.cs 2119-2240) — the `MapBlockReply` datagrams, including the `MAXPAYLOAD` cut a batch of long names makes.
- `ServerUtils.BuildQueryString`, `BuildXmlResponse` and `ParseXmlResponse` — the grid range envelope, as `GridServicesConnector.GetRegionRange` (425-474) posts it and `GridServerPostHandler.GetRegionRange` (414-461) answers it.

A grid region reaches the pin the way a region reaches one. Each row is built as a registered region, run through `GridRegion.ToKeyValuePairs` (IGridService.cs 411-439), and read back with `GridRegion`'s dictionary constructor (326-409), so the keys Robust answers and the fields the copy reads are the pin's own on both sides. Sixteen of the twenty-eight rows are edited key sets rather than registered regions: five around the constructor's `sizeX` and `sizeY` branches (a missing `sizeY`, a `sizeX` of 512 with and without one, a missing `sizeX`, both missing), seven a malformed cell (an access the constructor refuses, an empty access, a malformed uuid, a malformed texture, a malformed position, and the `flags` and `owner_uuid` cells the constructor hard-reads and the block copy never carries), one the `TryParse` refuses without throwing (`serverHttpPort`), two carrying a leading U+00A0, and `no-name`. They are what a malformed grid reply looks like, and `bad-access`'s `OverflowException` is the one the connector's catch turns into an empty range. `bad-texture` is the one that does not throw: `UUID.TryParse` leaves the field at zero.

Three harness choices keep the recording reproducible:

- The datagrams are captured off a real `LLUDPClient` under a full token bucket and a real `LLUDPServer`, as `tools/object-say-oracle` does for `SendChatMessage`. `SendMapBlock` only queues on the Land category, and `LLUDPClient.DequeueOutgoing` fires a queue-empty callback that needs an `ObjectQueueEngine` this harness does not build, so the drain walks the same outboxes in the same category order and hands each packet to the server's own `SendPacketFinal`.
- Every member set by reflection is read back after it is set, so a field the reflection missed cannot put a zero into the recording.
- Nothing wall-clock-derived is recorded. The queue cases move `spamBlocked` into the past instead of waiting 30 seconds, a deadline is recorded as a boolean, and the block length is `SPAMBLOCKTIMEms` read off the module by reflection.

`QueueCases.cs` holds the queue and block cases; `Program.cs` holds the rows, the datagrams and the envelope. Both are new Ferroan code; the C# sources are not copied.