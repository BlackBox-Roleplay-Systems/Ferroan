# Proxy bypass oracle

The reader behind the installed proxy route's recording,
[`fixtures/proxy-bypass/bypass.txt`](../../fixtures/proxy-bypass/bypass.txt): 70
`System.Net.WebProxy` answers on .NET 10.0.15 that
`crates/ferroan-outbound/src/proxy.rs` compares its own route against row by row.
Run it through the two `xtask` subcommands, which build it and hand it the
fixture:

```sh
cargo xtask proxy-bypass-oracle generate   # write the fixture on the runtime at hand
cargo xtask proxy-bypass-oracle verify     # regenerate and compare byte for byte
```

The pin builds one `WebProxy` out of the operator's two `[Startup]` keys at
`HttpRequestModule.cs` 100-114 (Pin10 `7dbaf74dd6`) and hands it to both of its
clients, so what a request does — carried by the route or sent to its own target —
is decided by `IsBypassed` and by the `Uri` the constructor reads out of the
value. Ferroan re-implements both readings rather than calling .NET, and this
program is the measurement the re-implementation is checked against.

The case list is ASCII literals in `Program.cs`, each beside the answer it
measures, in five sections. `BYPASS` is the pin's own route — `bypassOnLocal`
true, the key split on `;` with no trim of the whole string and of no element —
and carries the three readings `ProxyRoute` states: the port is never in the text
an element is matched against, the match is unanchored at both ends and
case-insensitive, and a metacharacter is a regex metacharacter. `LIST` is the
same list with the flag off, so an answer there is the element's and not the
loopback arm's; no host in it is one the arm bypasses on its own, because such a
row would be answered true whichever way the list read. `LOCAL` is the flag on
its own, over nine URLs and both flags, and is the control that says a `LOCAL`
true answer is the flag's. `URL` is what `new WebProxy(value, true)` reads out of
a value — the address, the host, the port, or the exception the pin's constructor
throws — and `PATTERN` is which elements the constructor compiles and which throw
`RegexParseException`, with the parser's own first line. `RUNTIME` is the CLR that
answered, `PROXY` the route every `BYPASS`, `LIST` and `PATTERN` row builds, and
`ROWS` the case count.

Two of the operator's values are spaces and a tab, and an exception element may
carry a backslash, so every field is TAB-separated with free text escaped — `\\`,
`\t`, `\n` and `\r` — and the backslash is escaped first so the two cannot be
confused.

The tool has no reference checkout and no database. `WebProxy`, `Uri` and `Regex`
are BCL, so the `csproj` references nothing but the SDK, and the answers belong to
whatever runtime the build picks up — which is why the `RUNTIME` line exists, why
it is 10.0.15 while the SDK that builds the tool is 10.0.114, and why
`crates/ferroan-outbound/src/proxy.rs` names the file's own line and not the
SDK's. `verify` prints the first differing line and the run's runtime when the
file and the regeneration differ: the answers belong to that runtime, so a
different patch can differ here and the file has to be regenerated on the runtime
it names.

The probe opens no socket and resolves no name. `IsBypassed` matches the bypass
list against the URI's own text and `bypassOnLocal` against literal addresses, so
the hosts are documentation names and loopback literals and the run is the same on
a machine with no network. No row names an address the measuring machine holds:
the flag also bypasses the machine's own addresses, which is divergence (1) in
[D-Q843](../../docs/decisions/D-Q843-the-installed-proxy-route.md), and a row for
one would verify on one host and fail on another. The probe's header states the
readings that tell Ferroan's host-only match apart from the pin's scheme-and-host
match and why they are not written as rows.

Build output goes under `.scratch/proxy-bypass-oracle/artifacts`, never into the
checkout.