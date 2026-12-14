# Time oracle

Records the .NET runtime values behind the Time row (Q510, P4.G12.13) in
`fixtures/time-row/measurements.txt`: the wall getters' answers at the ten
instants `fixtures/script-oracle/time.txt`'s wall sections inject and at the
getters section's injected instant, the tick-level six-digit truncation cases,
the `TotalRuntime` float spans in the pin's order and in the alternative f64
order, the carried-runtime and wrapped spans, the Windows zone id's resolution
on this host and the two format strings under both cultures. It does not build
Tranquillity, does not run Ferroan and is not part of `cargo xtask check`.

Regenerate from the repository root, then rewrite the digest beside the file
(`measurements.sha256` holds the SHA-256 of `measurements.txt` alone, hex plus
newline):

```sh
dotnet run --project tools/time-oracle -- fixtures/time-row/measurements.txt
sha256sum fixtures/time-row/measurements.txt
```

The program refuses to run unless `RuntimeInformation.FrameworkDescription`
contains `10.0.15`, the runtime the committed recording was measured on, the
way `tools/culture-oracle` and `tools/regex-oracle` pin theirs: any other
runtime prints its own description and exits 1. It sets
`CultureInfo.CurrentCulture` to en-US, the pin harness's culture (`Culture.cs`
84, which `tools/script-oracle` mirrors), and records the runtime's
description, the pin and the culture in the file's header lines.

Why the oracle runs the pin's expressions itself: `WallclockZone` is
`internal` on the pin, and the four seam-less getters (`llGetDate`,
`llGetTimestamp`, `llGetGMTclock` and `llGetUnixTime`) read `DateTime.UtcNow`
with no test seam, so the pin's engine cannot record them. `Program.cs`
transcribes the pin's own lines — `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
1883, 1884, 1913 and 1914, `Source/Phlox.ScriptEngine/WallclockZone.cs` 45-48
and `Source/InWorldz.Phlox/VM/RuntimeState.cs` 296-300 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in
[REFERENCES.md](../../docs/REFERENCES.md) — and records the installed
runtime's answers to them. What the pin's engine can record is already
recorded in [fixtures/script-oracle/time.txt](../../fixtures/script-oracle/time.txt),
and the fixture's own documentation, with the literals each section backs, is
in [fixtures/time-row/README.md](../../fixtures/time-row/README.md).

The six sections:

- `wall` — the ten instants' `date`, `ts`, `gmt`, `unix`, `la` and `utc`
  values, the GMT float's bits at the millisecond instant the replay's
  fraction case holds, and the getters section's injected instant
  (`2026-03-08T10:00:00.250Z`) with the four literals the replay holds at it.
- `truncate` — the tick-level digits the millisecond instants never carried:
  the seven-, six- and padded nine-digit spellings of four tick counts, each
  with its GMT value and bits, and the wall-truncated seconds beside them.
- `runtime` — the six spans in the pin's float order
  (`other + ((now - start) / 1000.0f)` on UInt64 operands), each with its
  value and bits, and the carried-runtime case a state restore takes
  (`SerializedRuntimeState.cs` 353-354).
- `order` — the same spans with the alternative f64 order beside them and the
  bit-compare `same` flag, plus the wrapped span the pin's unchecked UInt64
  subtraction produces on a backwards clock.
- `winid` — the Windows zone id `Pacific Standard Time` resolved on this host
  (its `Id` and `BaseUtcOffset`, or the exception it threw).
- `culture` — the two format strings under the invariant and the en-US
  culture, which agree because neither carries a culture-sensitive character.

Two tests tie the file to the literals mechanically:
`the_time_row_measurements_match_every_literal`
(`crates/ferroan-scripting/src/runtime.rs`) re-drives every `wall`,
`truncate`, `runtime` and `order` line through the production answers and
compares the file's SHA-256 with `measurements.sha256`, and
`the_getters_literals_match_the_committed_measurement`
(`crates/ferroan-scene/src/frame/tests/time_replay.rs`) ties the four
seam-less getters' literals at the injected instant to the `getters` line.
The `winid` and `culture` sections are evidence no literal cites and no test
reads: `winid` is the measurement behind the crate README's first recorded
deviation — the pin's `FindSystemTimeZoneById` resolves a Windows zone id on
.NET where chrono-tz carries the IANA database alone — and `culture` is the
measurement that the two format strings carry no culture-sensitive character
under either culture.

The program is the committed form of the three scratch probes the row's first
round ran ([docs/found/Q510.md](../../docs/found/Q510.md)): section `wall` is
probe.cs's instants loop (its items 2-5) with item 8 and the getters section's
injected instant, `truncate` is probe2.cs, `runtime` is probe.cs's item 6,
`order` is probe3.cs's two-order compare, and `winid` and `culture` are
probe.cs's items 1 and 7.