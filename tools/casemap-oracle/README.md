# Case-table oracle

The whole-space scan of .NET's `char.ToUpperInvariant` that Q447's
name-order arm rests on (P4.G6.1, the inventory getters). The pin's
`InvNameComparer.CompareChars`
(`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 5390-5397 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) reads each character's place
with `OrderLSL.IndexOf(char.ToUpperInvariant(c1))` over the ASCII-only
table at 5388, so a character whose invariant upper-case form is ASCII
reads a place in the table and one whose upper-case form is not reads -1.
Ferroan's port (`crates/ferroan-scene/src/inventory_order.rs`) answers -1
for every non-ASCII code unit, which is the same answer only where the
runtime's mapping never leaves ASCII; the port's one table place is
U+017F (ſ), which the runtime maps to 'S' at the table's place 57. This
tool re-runs the scan over every non-ASCII UTF-16 code unit, compares the
counts, the ASCII mapping and the five named characters against the table
committed in `Program.cs`, prints a FAIL line naming each difference, and
exits non-zero on any FAIL — so the arm's constants can be re-derived from
a run instead of resting on a record.

The mapping is the .NET runtime's, not the pin's and not a package's:
`char.ToUpperInvariant` reads the runtime's invariant table, so what can
move the answers is a runtime change. The pin is cited as the consumer of
the table (the `OrderLSL` literal at 5388 is transcribed into `Program.cs`
and read back against it there), not as something this tool builds.

The measured space is the UTF-16 code unit, because that is the space the
pin's comparer walks: `Compare` loops `name1[x]`, a char, so an astral name
reaches it as its surrogate pair. The row's first scratch probe walked code
points with `(char)cp` instead, and an explicit int-to-char conversion
truncates — every code point of the sixteen supplementary planes was
measured as its low code unit, 'ſ' was counted seventeen times, and the
"sixteen supplementary code points" of the record were the probe's own
artifact, not mappings of the runtime's table.
[docs/found/Q447.md](../../docs/found/Q447.md) carries the correction and
the arithmetic that closes the scratch run's counts against this tool's.

It is not the `inventory` recording set of
[tools/script-oracle](../script-oracle/README.md): that tool runs the pin's
Phlox engine and records what each getter answers for the thirteen names of
its set, none of which carries ſ or an astral character, so the recording
never reaches the long-s arm; this one measures the runtime's table over
the whole space the arm's input can take.

## Running

```sh
dotnet run --project tools/casemap-oracle
```

The build needs no package. The header line names the runtime the answers
came from; the program prints one line per section — `ok` or `FAIL` against
the committed table — then a summary, and exits non-zero on any FAIL.
`bin/` and `obj/` under the tool are git-ignored, and a run that must keep
the worktree clean can point the build elsewhere:

```sh
dotnet run --project tools/casemap-oracle -p:ArtifactsPath=<outside the worktree>
```

The recorded run at .NET SDK 10.0.114 (runtime .NET 10.0.15), 2026-12-17:

```text
casemap-oracle: Q447's case-table scan of char.ToUpperInvariant over the UTF-16 code units on .NET 10.0.15
  table length: 69 ok
  table place of 'S': 57 ok
  measured code units: 65408 ok
  unchanged: 62189 ok
  surrogates unchanged: 2048 ok
  non-ASCII mapping: 1170 ok
  ASCII mapping: 1 ok
  U+017F 'ſ' -> 'S' (U+0053) place 57 ok
  U+00DF 'ß' -> U+00DF 'ß' place -1 ok
  U+0131 'ı' -> U+0131 'ı' place -1 ok
  U+017F 'ſ' -> U+0053 'S' place 57 ok
  U+212A 'K' -> U+212A 'K' place -1 ok
  U+00E9 'é' -> U+00C9 'É' place -1 ok
casemap-oracle: all ok
```

## Regenerating

After a .NET runtime move, or on a host whose invariant table differs —
re-run the tool. Every `FAIL` line names the section, the run's answer and
the table's committed one; update the table in `Program.cs` and the long-s
arm and the unit test's expectations in `inventory_order.rs` from the
printed output, in that order, and record what moved in the item's
`docs/found/<Qid>.md`. Never edit the Rust constants to match a hand
calculation: the table and the arm both come from this program's runs.

---

OpenSim-NGC/OpenSim-Tranquillity @ `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
(the `OrderLSL` table at `LSLSystemAPI.cs` 5388 and `CompareChars` at
5390-5397, the consumers of the measured mapping); .NET SDK 10.0.114
carrying runtime .NET 10.0.15 (the runtime whose `char.ToUpperInvariant`
table is measured).