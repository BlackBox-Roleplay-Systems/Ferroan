# Single oracle

The .NET invariant parse-and-spell surface Q448's landmark text rests on
(P4.G6.2, the inventory edits and the inventory data request). The pin reads
a landmark asset's text at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
5922-5940 (Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): three
`float.Parse(parts[i], CultureInfo.InvariantCulture)` calls at 5931-5933
inside a `try` whose `catch` posts `string.Empty` (5948), one
`ulong.TryParse(parts[1], out handle)` at 5938, and one `pos.ToString()` at
5946 whose components are OpenMetaverse `Vector3`'s floats. Ferroan's port
answers those three surfaces with hand-written rules —
`crates/ferroan-scene/src/inventory_edits.rs`'s `dotnet_single_parse`,
`dotnet_ulong_parse` and `dotnet_single` — and this tool re-derives their
tables from a run of the runtime's own instead of resting on the record in
[docs/found/Q448.md](../../docs/found/Q448.md).

```sh
dotnet run --project tools/single-oracle
```

No package is restored or referenced, so the task-owned SDK alone builds and
runs it. The program prints the runtime it ran on, the invariant culture's
decimal and group separators, one `ok` or `FAIL` line per measured row, the
boundary sweep's count, and `all ok` or the number of FAILs; it exits non-zero
on any FAIL.

## What the tables hold

- **`ParseTable`**, 43 tokens the landmark walk can hand `float.Parse`, each
  recorded as the parsed value's own invariant spelling or as `threw
  <type>`. Of the 43, 24 the port accepts with it — including `NaN`, `nan`,
  `NAN`, `Infinity`, `infinity` and `-Infinity`, which the runtime reads
  case-insensitively, and the exponent's accepted shapes, one optional sign and
  then digits (`1e5`, `1E5`, `1e+5`, `1e-5`, `1e+05`, `-1e-5`, `1E-5`) — 16 the
  runtime refuses and the port refuses with it (`INF`, `0x10`, `1_000`, the empty
  token, `"."`, `"1.2.3"`, and the ten exponent shapes that carry a second sign,
  a sign after the first digit, or no digit at all: `1e++5`, `1e+-5`, `1e-+5`,
  `1e--5`, `1e5+`, `1e5-`, `1e+5+5`, `1e-5-5`, `1e+`, `1e-`), and the **three it
  accepts and the port does not**: `1,500` to 1500, the malformed `1,5` to 15,
  and `12,345,678.5` to 12345678, the last dropping its fraction. That divergence
  is
  [D-Q448-dotnet-parse-leniency](../../docs/decisions/D-Q448-dotnet-parse-leniency.md);
  the group separator the run prints is what makes it reachable. The ten exponent
  refusals are the ones the port's first exponent arm took — it read `'+'`
  unconditionally and `'-'` whenever no digit had been seen, so all ten parsed
  here where the runtime throws — and `dotnet_single_parse` now refuses every one
  of them, held by
  `the_exponent_takes_one_optional_sign_and_no_second`.
- **`SpellTable`**, 18 singles the answer text can carry, each recorded as the
  string the runtime prints, with the two boundaries the rule turns on among
  them: `123456789` fixed at `123456790` and `1234567890` scientific at
  `1.234568E+09`, `0.0001` fixed and `0.00001` scientific at `1E-05`.
- **`UnsignedTable`**, 11 tokens under `ulong.TryParse`'s default
  `NumberStyles.Integer`, which is the overload the pin calls. The port and
  the runtime agree on every one, so this surface needed no decision entry.
- **`TheBoundaryRule`**, the rule itself rather than its samples: over three
  mantissas and every exponent from -9 to 12 — 66 values, each built by
  parsing its own exponent form so the exponent under test is the one the
  runtime reads back — `E` appears in the printed form exactly when the
  exponent is below -4 or above 8. The mutated run below shows what that
  sweep catches: moving the lower boundary to -3 reddens `1E-04`, which the
  runtime prints `0.0001`, fixed.

## The recorded run

.NET SDK 10.0.114 carrying runtime 10.0.15, 2026-12-17:

```
runtime 10.0.15
invariant separators decimal [.] group [,]
parse [128.5] ok [128.5]
...
boundary ok (66 values, scientific below -4 and above 8)
all ok
```

75 measured rows plus the boundary sweep — 76 `ok` lines — `all ok`, exit 0. The
75 are 43 `parse` rows, 21 `spell` rows (the 18 the table holds and the three
specials the program prints beside them, `NaN`, `Infinity` and `-Infinity`) and
11 `ulong` rows, counted off the run's own line prefixes and not off the tables.

## Mutation check

Three table and rule edits, each applied to `Program.cs`, run, and the file
restored by SHA-256 before the next; each reddened on a `FAIL` line and not
merely on an exit code, because a build error also exits non-zero and was
mistaken for a witness on the first attempt at this check.

| edit | exit | FAIL lines |
| --- | --- | --- |
| `("1,500", "1500")` → `("1,500", "15000")` | 1 | `parse [1,500] FAIL (got [1500] table [15000])` |
| the boundary rule's `-4` → `-3` | 1 | `boundary [1E-04] FAIL (printed [0.0001] scientific False, rule True)` and three more |
| `("NaN", "NaN")` → `("NaN", "NAN")` | 1 | `parse [NaN] FAIL (got [NaN] table [NAN])` |

## What can move the answers

The runtime's, not the pin's and not a package's: `float.Parse`,
`float.ToString` and `ulong.TryParse` under `CultureInfo.InvariantCulture` are
BCL, and the header line names the runtime every run took. The pin is the
consumer of the surface — the three calls at 5931-5938 and the `ToString` at
5946 — and nothing here builds it. A runtime move that changed any answer
reddens that row and the boundary sweep with it, which is the point: the port's
rules and the two divergence entries beside them rest on these measurements
rather than on the note that recorded them.