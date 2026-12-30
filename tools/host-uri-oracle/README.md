# Host-uri oracle

The reader behind the foreign-write endpoint's recording,
[`fixtures/grid/host-uri.txt`](../../fixtures/grid/README.md): 46 `new OSHHTPHost(url)`
answers at [Pin10](../../docs/REFERENCES.md) `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
on .NET 10.0.15, which `crates/ferroan-config/src/grid_info.rs` and
`crates/ferroan-region/src/profile_writes.rs` compare the port against row by row.
Run it through the two `xtask` subcommands, which build it and hand it the case
list:

```sh
cargo xtask grid host-uri-generate   # write the fixture on the runtime at hand
cargo xtask grid host-uri-verify     # regenerate and compare byte for byte
```

`xtask/src/host_uri.rs` enumerates the case list from the families the
recording's labels name — the empty text, the reviewer's own text and its no-port
twin, the nine sigma contexts the final-sigma rule is probed with — none of which the two mappings differ on — the twenty-one code
points the invariant-table sweep below found, and the thirteen shapes the grammar
tests already seat — and writes one `<label> <hex>` line per case under
`.scratch/host-uri-oracle/cases.txt`, the hex the arriving text's UTF-8 bytes.
The texts are hex-encoded because every attempt to type a non-ASCII literal into
a shell or an editor arrived corrupted
([docs/found/Q29d.md](../../docs/found/Q29d.md)), and the Rust source below keeps
the same rule and spells every name as `\u{...}` escapes.

This program decodes each text, runs the pinned constructor, and writes the
file: the `RUNTIME` line from the runtime that answers, the `PIN` line the
`--revision` argument carries, one
`URI <label> <hex> <hex> <Valid|Refused> <hex> <hex>` row per case — the
arriving text, `url.ToLowerInvariant()` on its own so the casing is witnessed
even where the constructor refuses the text, the constructor's
`IsValidHost`, its `.URI`, and the `IdnHost` of that `URI` — every field `-`
when empty — and the `ROWS` line counting them. `verify` compares the
regenerated file with the committed one and prints the first differing line when
they differ, together with the run's runtime and pin: the answers belong to that
pair, so a different patch runtime or revision can differ here and the file must
be regenerated on the pair it names.

Two things this reader does differently from
[tools/host-name-oracle](../host-name-oracle/README.md). It needs the reference
checkout, because the answer is the pinned constructor's and not the BCL's
alone, so `xtask/src/host_uri.rs` runs
[`crate::oracle_reference::prepare`](../../xtask/src/oracle_reference.rs) to
check the pin out under `.scratch/oracle-sources` and the build runs against that
clone and never against the read-only one. And it carries a `PIN` line, because
`OSHHTPHost` is `OpenSim.Framework`'s own code at a revision and the fixture has
to say which. The constructor is called with its default `withDNSResolve`, so
nothing here resolves a name or opens a socket, and an exception escaping it is a
hard error rather than a row: `GridInfo.cs` 273-278 catches everything and leaves
`URI` empty, so an escape would be a difference from the pin and not an answer.

Build output goes under `.scratch/host-uri-oracle/artifacts`, never into the
checkout.

## The invariant-table sweep

`to_lower_invariant` in `crates/ferroan-config/src/grid_info.rs` is
`GridInfo.cs` 202's `url.ToLowerInvariant()`, and the twenty-one code points
`INVARIANT_TABLE_GAPS` names are the whole of the difference between it and
Rust's `char::to_lowercase`, the per-character mapping the sweep below runs
against it. That is a measurement and not a reading of a chart, so it is
recorded here: a sweep of every code point from U+0000 to U+10FFFF through both
mappings, skipping the surrogates, on the runtime `fixtures/grid/host-names.txt`
names (10.0.15) and on rustc 1.100.0.

The twenty-one are **not** the whole of the difference between the pin and
Rust's `str::to_lowercase`, and that gap is the defect Q861's fix closed.
`str::to_lowercase` carries Unicode's Greek final-sigma contextual rule on top
of the tables, and a sweep that compares one code point at a time cannot see a
rule that reads the characters beside it. What the rule does is not written
down anywhere in this repository and is not one clause; [Q861](../../docs/found/Q861.md) records
the probes that failed to reduce it to one. So `to_lower_invariant`'s own
doc in `crates/ferroan-config/src/grid_info.rs` names both differences and
stops there, and `the_two_casings_differ_on_these_rows` names the nine
agreeing sigma rows as the witness instead.

The .NET half writes one `<cp> <hex of each UTF-16 unit of the answer>` line per
code point. It has to decode the answer back to code points, because .NET
answers an astral lowercase character as a surrogate pair and Rust answers it as
one code point, and comparing the two spellings raw reports a million false
divergences:

```csharp
// Sweep.cs — ASCII-only source; every value is built from a number.
using System.IO;
using System.Text;
class Sweep {
    static string HexCp(string s) {
        var sb = new StringBuilder();
        int i = 0;
        while (i < s.Length) {
            int cp;
            if (char.IsHighSurrogate(s[i]) && i + 1 < s.Length
                    && char.IsLowSurrogate(s[i + 1])) {
                cp = char.ConvertToUtf32(s[i], s[i + 1]);
                i += 2;
            } else {
                cp = s[i];
                i += 1;
            }
            if (sb.Length > 0) sb.Append(' ');
            sb.Append(cp.ToString("X6"));
        }
        return sb.Length == 0 ? "-" : sb.ToString();
    }
    static void Main(string[] a) {
        var w = File.CreateText(a[0]);
        for (int cp = 0; cp <= 0x10FFFF; cp++) {
            if (cp >= 0xD800 && cp <= 0xDFFF) continue;
            w.Write(cp.ToString("X6"));
            w.Write(' ');
            w.WriteLine(HexCp(char.ConvertFromUtf32(cp).ToLowerInvariant()));
        }
    }
}
```

The Rust half writes the same shape from `char::to_lowercase`, which is the
per-character mapping and carries no contextual rule:

```rust
// sweep.rs
use std::io::Write;
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).expect("create"));
    for cp in 0u32..=0x10FFFF {
        let Some(c) = char::from_u32(cp) else { continue };
        let mut low = String::new();
        for d in c.to_lowercase() {
            low.push(d);
        }
        let hex = if low.is_empty() {
            "-".to_owned()
        } else {
            low.chars()
                .map(|d| format!("{:06X}", d as u32))
                .collect::<Vec<_>>()
                .join(" ")
        };
        writeln!(out, "{cp:06X} {hex}").expect("write");
    }
}
```

`join -j 1` on the two sorted files and the rows whose second and third columns
differ are the divergence set. It is twenty-one code points, every one of them a
case where **the runtime answers the character unchanged and Rust lowercases
it**, and not one the other way round: U+0130, U+A7DD, U+A7E2, U+AB6C, U+AB6D
and the sixteen U+1DF40, U+1DF48, U+1DF4A, U+1DF4D, U+1DF51, U+1DF68, U+1DF6A,
U+1DF6C, U+1DF6E, U+1DF72, U+1DF74, U+1DF76, U+1DF78, U+1DF7A, U+1DF7C and
U+1DF7E. Python 3.14.10's `unicodedata` 16.0.0 calls all but U+0130 unassigned,
so the two case tables are of different vintages and neither is wrong about the
other's runtime.

That last point is a caveat and not a curiosity, and it is the same one
`crates/ferroan-config/src/win32_case.rs` puts on the crate's recorded uppercase
table: .NET's case mappings come from ICU on the host running .NET, so a grid on
a newer runtime can answer a code point added to Unicode since. Re-run the sweep
against that runtime before moving `INVARIANT_TABLE_GAPS`, and regenerate
`fixtures/grid/host-uri.txt` on the runtime the fixture names, because the
`gap-` rows are what `host-uri-verify` re-derives and a stale runtime turns them
into a failure rather than into a silent divergence.

The sweep's two programs are not committed: a C# entry point cannot live beside
the oracle's own without a second `Main`, and the comparison needs both halves at
once, so the measurement ran as scratch programs under `.scratch/`. What *is*
committed is its result and its standing check — the twenty-one `gap-` rows of
the fixture, which every `host-uri-verify` re-derives from the runtime, and
`the_gaps_are_the_ones_the_sweep_found` in `crates/ferroan-config/src/grid_info.rs`,
which walks `INVARIANT_TABLE_GAPS` in both directions and fails when a toolchain
upgrade closes one of the gaps, at which point the fix is to re-run the sweep
above and move the list.