# Land stat oracle

Runs the `LLSDxmlEncode2` Add* family from the `UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9 package (assembly version 1.2.0.0) — the assembly the pin's `Directory.Build.props` 32 references — over the row shapes `LLClientView.SendLandStatReply` (`LLClientView.cs` 3611-3688 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes for a land stat report, and records every case's exact bytes in `fixtures/land-stat/events.txt`. It does not run Ferroan, builds no Tranquillity source and needs no pin checkout: the package version is the whole stack. Ordinary `cargo xtask check` does not run it.

```sh
dotnet run --project tools/land-stat-oracle -c Release -- fixtures/land-stat
```

The version check refuses any assembly other than 1.2.0.0. The recording is runtime-independent — the encoder is the package's own code, not a runtime table — so the fixture carries no runtime line and regenerates identically on any machine; the output is plain ASCII hex with no timestamps or paths.

What the oracle transcribes is the method's own call sequence, read off the source above: `StartEvent` (`EventQueueGetHandlers.cs` 48-56) and `EndEventToBytes` (68-73) around the `RequestData` array and its one map (3643-3647), the `lsrpia.Length > 0` test (3649), the `ReportData` row loop (3651-3667) and the `DataExtended` loop (3669-3683). What only the assembly knows is the byte rule each `AddElem` overload writes, and that is the part the recording exists for. `LandStatReportItem`'s field types decide the overload, and three of its rules are the ones this element got wrong when it was written by hand from the C#:

- five figures are `uint` — `SendLandStatReply`'s own `reportType` and `requestFlags` parameters (3611), `TotalObjectCount` as `(uint)lsrpia.Length` (3646), and `TaskLocalID` and `Time` — and `AddElem(string, uint)` writes four **big-endian** bytes in `<binary>`, so `0x80000001` is `gAAAAQ==` and a zero word is `AAAAAA==` and not an empty byte array;
- three positions and the score are `float`, written as `Single.ToString(InvariantCulture)`, so `128.3f` is `<real>128.3</real>` and not the widened double's digits, and `0.1f` is `<real>0.1</real>`;
- `Bytes` is an `int` the method casts to a `float` at 3678, so `16777217` is `<real>16777216</real>`, and `Urls` is the one `int` that stays an integer, `<integer />` at zero.

`AddArrayAndMap` opens an array and a map with one call and `AddEndMapAndArray` closes both, so the header is `<array><map>…</map></array>` and a viewer reads it as `RequestData[0]`. A nil id is `<uuid />` and an empty name is `<string />`, both in the builder family alone.

What consumes the fixture:

- `crates/ferroan-scene/src/land_stat/tests.rs` — `the_event_is_the_bytes_the_pin_enqueued` compares `land_stat_event`'s bytes against all six cases. Each comparison first checks the case's recorded `in=` is the exact report the test feeds, so no case can answer for a different one.

## Regenerating the fixture

1. Move nothing: the package version is pinned above and in `LandStatOracle.csproj`, and the oracle refuses any other assembly.
2. Run the command above; it overwrites `fixtures/land-stat/events.txt`.
3. Run `cargo test -p ferroan-scene land_stat`. A changed verdict fails a test where the port and the assembly now disagree; investigate before touching any expectation. The case list lives in `Program.cs`, in `recorded_cases()` in `crates/ferroan-scene/src/land_stat/tests.rs`, in the case list in [fixtures/land-stat/README.md](../../fixtures/land-stat/README.md), and in the case-name assertion the same test pins, which is what notices when a regenerated fixture changes shape.
