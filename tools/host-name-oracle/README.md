# Host-name oracle

The reader behind the host gate's recording,
[`fixtures/grid/host-names.txt`](../../fixtures/grid/host-names.txt): 457
`Uri.CheckHostName` answers on .NET 10.0.15 that
`crates/ferroan-services/src/grid/host_name.rs` compares the port against row
by row. Run it through the two `xtask` subcommands, which build it and hand it
the case list:

```sh
cargo xtask grid host-names-generate   # write the fixture on the runtime at hand
cargo xtask grid host-names-verify     # regenerate and compare byte for byte
```

`xtask/src/host_names.rs` enumerates the case list from the families the
recording's labels name — padding and punctuation characters between two
letters, the literal host forms, the label-cutoff repeats and the five
single-code-point sweeps — and writes one `<label> <hex>` line per case under
`.scratch/host-name-oracle/cases.txt`, the hex the name's UTF-8 bytes. The
names are hex-encoded because every attempt to type a non-ASCII literal into a
shell or an editor arrived corrupted
([docs/found/Q29d.md](../../docs/found/Q29d.md)).

This program decodes each name, asks the runtime, and writes the file: the
`RUNTIME` line from the runtime that answers, the `ENUM` line read off
`UriHostNameType` itself, one `HOST <label> [<hex>] <answer> <utf-16 length>`
row per case — the hex field absent for the empty name — and the `ROWS` line
counting them. `verify` compares the regenerated file with the committed one
and prints the first differing line when they differ, together with the run's
runtime: the answers belong to that runtime, so a different patch can differ
here and the file must be regenerated on the runtime it names.

The tool has no reference checkout and no database. `Uri.CheckHostName` is
BCL, so the `csproj` references nothing but the SDK, and the answers belong to
whatever runtime the build picks up — which is why the `RUNTIME` line exists
and why `host_name.rs` checks it. The case list cannot live under
`tools/grid-oracle`: that SDK project compiles every `.cs` file beside its own
`Program.cs`, so a second entry point there would not build (D202).

Build output goes under `.scratch/host-name-oracle/artifacts`, never into the
checkout.