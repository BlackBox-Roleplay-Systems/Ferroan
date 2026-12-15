# The grid port parse's measured .NET runtime values

`measurements.txt` is the recording behind the grid port parse's
(Q544, P4.G22.1) expected values: the port grammar
`crates/ferroan-scene/src/grid_info.rs`'s `try_parse_port` answers and its
test reads. The pin's line delegates the port to the runtime —
`Source/OpenSim.Framework/GridInfo.cs` 234 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in [REFERENCES.md](../../docs/REFERENCES.md),
`if (!int.TryParse(sport, out tmp) || tmp < 0 || tmp > 65535) return;` —
and `int.TryParse`'s default overload is `NumberStyles.Integer`, whose
white space, sign and NUL handling is a runtime question the row's scratch
probes answered on .NET 10.0.15 under en-US
([docs/found/Q544.md](../../docs/found/Q544.md)).

The file has two sections. `sweep` answers, for each of the nineteen
characters the boundary sweep names — every character `Char.IsWhiteSpace`
names, plus NUL and the two control separators U+001C and U+001F beside
them — whether `int.TryParse` accepts it at each end of `8080`
(`lead`/`trail`), beside `Char.IsWhiteSpace`'s own answer (`ws`): the
measured trim set is the ASCII white space (U+0009-U+000D, U+0020) and
nothing else, the Unicode spaces are white space to `Char.IsWhiteSpace`
and the parse still refuses them, and NUL is asymmetric (a trailing NUL
rides, a leading one does not). `port` answers, for each of the thirty-nine
port texts — the white space, sign and Unicode-space cases, the NUL
asymmetry, the port texts the URI-level test drives, and the digit and
range cases — the pin's own verdict chain's answer: `parsed` (the
`int.TryParse` result), `tmp` (its value, `-` when it refused) and
`verdict` (`parsed && tmp >= 0 && tmp <= 65535`, the pin's line).

[tools/grid-port-oracle](../../tools/grid-port-oracle/Program.cs) is new
Ferroan code. It does not build Tranquillity: the verdict chain is the
pin's own line over BCL calls alone, so the oracle runs it as transcribed,
the way [tools/time-oracle](../../tools/time-oracle/Program.cs) runs the
Time row's. It refuses to run unless `FrameworkDescription` contains
`10.0.15`, the runtime the committed recording was measured on, and it is
the committed form of the row's two scratch probes
(`.scratch/tmp/ws-probe.log` and `.scratch/tmp/parse-probe.log`, neither
carried by the tree): the committed re-run of 14 December 2026 reproduces
every verdict those two logs carry — the nineteen sweep lines and the
twenty-three port entries byte for byte in value — and adds the sixteen
entries the tests need beyond them (the 9000-based URI-level port texts and
the `65535`, `65536`, `-1`, `99999999999` and `2147483648` range cases).

Regenerate from this repository:

```
dotnet run --project tools/grid-port-oracle -- fixtures/grid-port/measurements.txt
```

and rewrite the digest beside the file — `measurements.sha256` holds the
SHA-256 of `measurements.txt` alone, hex plus newline, in the shape the
script-oracle sets' own digests take:

```
sha256sum fixtures/grid-port/measurements.txt
```

One test ties this file to the production parse mechanically:
`the_port_parse_follows_the_pins_try_parse_grammar` (in
`crates/ferroan-scene/src/grid_info.rs`'s test module) reads every verdict
from this file — re-driving each `sweep` line's character through
`try_parse_port` at each end of `8080`, and each `port` line's text through
the raw parse and then through the whole `HostUri::parse` against the
measured verdict — and compares the file's SHA-256 with the digest committed
beside it, so neither side moves without the other failing. The values the
pin's own engine answers end to end through the script oracle are in
[../script-oracle/grid-info.txt](../script-oracle/grid-info.txt); this file
carries the runtime grammar that recording's URIs run through.