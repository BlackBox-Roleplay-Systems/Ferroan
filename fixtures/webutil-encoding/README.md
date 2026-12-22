# The notice encoding, recorded

`encoding.json` is the recording of `System.Net.WebUtility`'s answers that the
pin's groups change notice encodes and decodes with: `GroupsChangeNotice.cs`
(Addons/OpenSim.Addons.Groups at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in [REFERENCES.md](../../docs/REFERENCES.md))
builds the notice body with `WebUtility.UrlEncode` (112, the `GroupIDs`, and
114, the `AgentIDs`) and decodes a received body's values with
`WebUtility.UrlDecode` (124). The port is the `url_encode`/`url_decode` pair in
[crates/ferroan-services/src/groups/change_notice.rs](../../crates/ferroan-services/src/groups/change_notice.rs),
which is `WebUtility`'s and not `System.Web.HttpUtility`'s — the two differ in
the keep set, the hex case and the escape shapes, and
[docs/found/Q33f.md](../../docs/found/Q33f.md) carries the measured
differences.

[tools/webutil-oracle](../../tools/webutil-oracle/Program.cs) is new Ferroan
code. It does not build Tranquillity: it records every character
U+0020..U+007E one at a time — the keep set, the space and the escaped bytes
are each the recording's own line — beside the four literals the notice's body
and the pin's own tests reach (the empty text, `é`, the mixed keep/escape line
and a hypergrid visitor's universal identifier), and the fourteen decode cases
the probe measured (`+` as a space, `%XX` in either hex case, an escape that
is not two hex digits staying literal with the scan continuing after it, the
lossy UTF-8 decode of invalid sequences, the NUL byte and the round trip of
the encoded visitor identifier). The oracle refuses to run unless
`FrameworkDescription` contains `10.0.15`, the runtime the encoding was
measured on under SDK 10.0.114 and the one the pin's harness ran on; the
recording carries the runtime, the pin and the method beside the cases.

Regenerate from this repository:

```
dotnet run --project tools/webutil-oracle -- fixtures/webutil-encoding/encoding.json
```

`cargo test -p ferroan-services --lib groups::change_notice` checks the
committed recording against the port: `the_encoder_is_the_probed_webutility_one`
re-drives every recorded encode case through `url_encode` and
`the_decoder_is_the_probed_webutility_one` every recorded decode case through
`url_decode`, and both first bind the recording's pin and runtime. Editing the
recording or the port without the other fails the tests; regenerating the
recording is how a runtime move rebinds them — and the oracle refuses the move
until its answers are measured again. The wire capture in
[fixtures/groups/change-notices.json](../groups/change-notices.json) is the
other half of the evidence: the pin's own `Post` putting the encoded body on
the wire, which the replay compares byte for byte.