# The Time row's measured .NET runtime values

`measurements.txt` is the recording behind the Time row's (Q510, P4.G12.13)
expected values that the pin's engine cannot record: the wall getters'
answers at the ten instants `fixtures/script-oracle/time.txt`'s wall sections
inject and at the getters section's injected instant, the tick-level
six-digit truncation cases the seam instants never carried, the
`TotalRuntime` float spans in the pin's order and in the alternative f64
order, the carried-runtime and wrapped spans, the Windows zone id's
resolution on this host and the two format strings under both cultures.

The pin's lines delegate every one of these to the runtime —
`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 1883, 1884, 1913 and 1914,
`Source/Phlox.ScriptEngine/WallclockZone.cs` 45-48 and
`Source/InWorldz.Phlox/VM/RuntimeState.cs` 296-300 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in
[REFERENCES.md](../../docs/REFERENCES.md) — and what the pin's engine can
record is already recorded in
[fixtures/script-oracle/time.txt](../script-oracle/time.txt): the wall
sections through the `WallclockUtcNow` seam and the script-time section's
`engine-read` `TotalRuntime` lines beside every said line.

[tools/time-oracle](../../tools/time-oracle/Program.cs) is new Ferroan
code. It does not build Tranquillity: `WallclockZone` is `internal` on the
pin and the four seam-less getters read `DateTime.UtcNow` with no test
seam, so the oracle runs the pin's own expressions on the installed .NET
runtime and records the answers. It refuses to run unless
`FrameworkDescription` contains `10.0.15`, the runtime the committed
recording was measured on, the way `tools/culture-oracle` pins its own, and
it is the committed form of the three scratch probes the row's first round
ran ([docs/found/Q510.md](../../docs/found/Q510.md)): section `wall` is
probe.cs's instants loop (its items 2-5) with item 8 and the getters
section's injected instant, `truncate` is probe2.cs, `runtime` is
probe.cs's item 6, `order` is probe3.cs's two-order compare, and `winid`
and `culture` are probe.cs's items 1 and 7.
The committed re-run of 12 December 2026 reproduced probe2's and probe3's
scratch logs byte for byte and every value the Rust literals hold.

Regenerate from this repository:

```
dotnet run --project tools/time-oracle -- fixtures/time-row/measurements.txt
```

and rewrite the digest beside the file — `measurements.sha256` holds the
SHA-256 of `measurements.txt` alone, hex plus newline, in the shape the
script-oracle sets' own digests take:

```
sha256sum fixtures/time-row/measurements.txt
```

Two tests tie this file to the literals mechanically.
`the_time_row_measurements_match_every_literal` (in
`crates/ferroan-scripting/src/runtime.rs`'s test module — the
carried-runtime line needs that module's private `lock_marks`) re-drives
every `wall`, `truncate`, `runtime` and `order` line through the
production answers and compares each with the line's own values, and
compares the file's SHA-256 with `measurements.sha256`.
`the_getters_literals_match_the_committed_measurement` (in
`crates/ferroan-scene/src/frame/tests/time_replay.rs`) ties the four
seam-less getters' literals at the injected instant to the `getters` line,
the GMT literal through the script's own `F()` spelling. The `winid` and
`culture` sections are evidence no literal cites and no test reads:
`winid` is the measurement behind the crate README's first recorded
deviation — the pin's `FindSystemTimeZoneById` resolves a Windows zone id
on .NET where chrono-tz carries the IANA database alone — and `culture`
is the measurement that the two format strings carry no
culture-sensitive character under either culture.

The literals the recording backs, each named beside its derivation in the
code: `the_answers_match_the_probe_at_every_instant`,
`the_gmt_clock_keeps_the_pins_float_bits`,
`the_six_fractional_digits_truncate_not_round`, `the_texts_match_the_probe`
and `the_spring_forward_jump_is_recorded_not_smoothed` in
`crates/ferroan-scripting/src/wallclock.rs`;
`the_runtime_arithmetic_is_the_pins_float_arithmetic`,
`a_carried_runtime_adds_to_the_live_span` and
`a_backwards_clock_wraps_like_the_pins_unchecked_subtraction` in
`crates/ferroan-scripting/src/runtime.rs`; and the four seam-less getters'
literals at the injected instant in
`crates/ferroan-scene/src/frame/tests/time_replay.rs`. A move of this file
without the literals fails the two tests above; a runtime or pin move
re-records here, rewrites the digest, and re-points the literals'
derivations beside them.