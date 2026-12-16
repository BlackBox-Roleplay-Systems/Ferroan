# Hypergrid arrival fixtures

The Hypergrid groups connector's arrival decision table (P5.23j, Q756), recorded at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` by [tools/hg-arrival-oracle](../../tools/hg-arrival-oracle/README.md) on .NET 10.0.14.

The seventeen-case table is a **transcription, not a pin recording** ([D261](../../docs/DECISIONS.md)): the oracle re-derives the handler's gates and forward loop in its own C# from the pin's lines 165–179 — it runs no OpenMetaverse, Nini or Tranquillity code — so the digest proves that the Rust port and the transcription agree and that the table covers every condition the row names, not that the reading of those lines is the pin's. The fetch half carries no such caveat: it is the pin's compiled code, recorded by [tools/offlineim-oracle](../../tools/offlineim-oracle/README.md) and read back by the test below.

| File | What it is |
| --- | --- |
| [cases.json](cases.json) | The input: seventeen gate combinations and fetch answers, each with the handler's six reads and what `GetMessages` answered. |
| [digest.json](digest.json) | The oracle's output: the pin, the two cited source ranges, the `ViaHGLogin` value it transcribes, the case count and the SHA-256 of one canonical line per case. |
| [literals.json](literals.json) | Eight recorded lines in full — the order case, the gate refusals the row names, the two answers that forward nothing on an open gate, the closed gate over a stored set, and the bit set beside `ViaLogin`. |

`crates/ferroan-region/tests/hg_arrival_fixtures.rs` rebuilds every line from the region's real handler — `hg_groups::on_complete_movement`, the port of `GroupsServiceHGConnectorModule.OnCompleteMovementToRegion` (162–179) — over a transfer module the arriving visitor is a root of, and compares the canonical text's SHA-256 with `digest.json` and the eight lines with `literals.json`.

The recording keeps each forwarded message's identity and order, not a count, so a reversed, dropped or filtered send changes a line. It keeps `fetched` and `consumed` apart: a closed gate reports `fetched=no consumed=no`, because the pin's `if` at 172–173 wraps the `GetMessages` call at 175 and the service's delete (116–117) runs inside the fetch, so a closed gate leaves the stored set in place.

`consumed` is the fetch's contract projected through the gate, and the contract is read off the pin rather than assumed: the same test file asserts, from [fixtures/offlineim](../offlineim/README.md) — `tools/offlineim-oracle`'s recording of the compiled `OfflineIMService` on SQLite at this pin, storing rows for the same principal `cases.json` arrives as — that the get answered all three stored messages and left no row for it, that the identical get then answered the empty list, and that the get the recording makes before any store answers it too. A handler that fetched where a gate is closed, or a rule that did not match what the service does, fails one of those assertions.

Two neighbouring recordings carry what this one does not. The fetch's own behaviour — the stored set decoded, then the rows deleted, and no delete when the set is empty — is the pin's real code, recorded by [tools/offlineim-oracle](../../tools/offlineim-oracle/README.md) in [fixtures/offlineim](../offlineim/README.md) against the compiled `OfflineIMService` and the three `im_offline` stores. The routing each forwarded message gets is `MessageTransferModule`'s, recorded by [tools/instant-message-oracle](../../tools/instant-message-oracle) in [fixtures/instant-message](../instant-message/README.md).

Regenerate from the repository root (the runtime check refuses any other .NET):

```sh
dotnet build tools/hg-arrival-oracle
dotnet exec --fx-version 10.0.14 .scratch/hg-arrival-oracle/Debug/HgArrivalOracle.dll \
  fixtures/hg-arrival/cases.json \
  fixtures/hg-arrival/digest.json \
  fixtures/hg-arrival/literals.json
```