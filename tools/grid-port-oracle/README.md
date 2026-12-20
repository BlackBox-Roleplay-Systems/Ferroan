# Grid port oracle

Records the .NET runtime values behind the grid port parse (Q544,
P4.G22.1) in `fixtures/grid-port/measurements.txt`: the characters
`int.TryParse` trims around the port digits at each end, the NUL
asymmetry, and the white space, sign, digit and range cases, each answered
through the pin's own verdict chain
(`Source/OpenSim.Framework/GridInfo.cs` 234 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`,
`if (!int.TryParse(sport, out tmp) || tmp < 0 || tmp > 65535) return;`).
It does not build Tranquillity, does not run Ferroan and is not part of
`cargo xtask check`.

The `flag` section carries the same grammar's digit-count verdicts for the
`llHTTPRequest` flag parse (Q372, P4.F3.8): the flag text's parse
(`LSLSystemAPI.cs` 15092 at Pin10, and the module's walk re-parsing what the
body accepted) is `int.TryParse` on script-supplied text with the parse alone
as its verdict — the i32 range is the only digit refusal, and a digit run
carries no length rule, so leading zeros never count against the range. The
rows are the Q372 first-pass review's probe's, and
`crates/ferroan-scene/src/http_request.rs`'s
`the_flag_parse_follows_the_measured_grammar` re-drives every one through
`parse_flag_int`.

Regenerate from the repository root, then rewrite the digest beside the
file (`measurements.sha256` holds the SHA-256 of `measurements.txt` alone,
hex plus newline):

```sh
dotnet run --project tools/grid-port-oracle -- fixtures/grid-port/measurements.txt
sha256sum fixtures/grid-port/measurements.txt
```

The program refuses to run unless `RuntimeInformation.FrameworkDescription`
contains `10.0.15`, the runtime the committed recording was measured on, the
way `tools/time-oracle` and `tools/culture-oracle` pin theirs: any other
runtime prints its own description and exits 1. It sets
`CultureInfo.CurrentCulture` to en-US, the pin harness's culture
(`Culture.cs` 84, which `tools/script-oracle` mirrors), and records the
runtime's description, the pin and the culture in the file's header lines.

Why the oracle runs the pin's expression itself: the verdict chain is the
pin's own line over BCL calls alone — `int.TryParse` and the range
comparison — with no pin type in it, so there is nothing to build; the
port grammar is what the row's scratch probes measured on this runtime
([docs/found/Q544.md](../../docs/found/Q544.md)), and this program is their
committed form. The pin's engine answers the same URIs end to end through
the script oracle's recording, `fixtures/script-oracle/grid-info.txt`.