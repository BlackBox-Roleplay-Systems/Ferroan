# The restart case's float measurement

Q726's `restart` recognizer converts every `ParamList` block through
`Utils.TryParseSingle`, a method of UtopiaSkye.OpenMetaverse 1.2.9 — the
package the pin links (`Directory.Build.props` 30–31 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — and that library's grammar is
stated nowhere in the pin's source. This directory holds the instrument that
measured it and the one sample of what it measured, the way
[fixtures/maptile-refresh](../maptile-refresh/README.md) holds Q675's
instruments and their samples.
The Rust side is `crates/ferroan-client/src/estate_owner_message.rs`'s
`try_parse_single_omv`, which mirrors the sample's OM column, and every row
its test `try_parse_single_omv_is_float_without_the_group_comma` asserts is a
row of that column.

| file | what it is |
| --- | --- |
| `TryParseSingleProbe.cs` | the instrument — confirms the method by reflection, then calls the one the pin's restart case calls, `Utils.TryParseSingle(string, out float)`, over the tokens the restart case can be handed (signed and unsigned integers, decimals, exponents, the group comma, the NaN and infinity words, U+221E with and without a sign, padded and tabbed fields, empty and garbage fields, digits outside ASCII), printing each answer's `(int)timeSeconds` cast and five candidate BCL readings beside it. |
| `try-parse-single.txt` | its sample — runtime 10.0.15, .NET SDK 10.0.114, the package the pin links. |

Run it from the repository root with the .NET 10 SDK:

    dotnet run -v:q fixtures/estate-restart/TryParseSingleProbe.cs

`-v:q` leaves MSBuild's own verbosity out, so the sample is exactly the
program's stdout and nothing else. The run restores UtopiaSkye.OpenMetaverse
1.2.9 from NuGet, and the sample beside it is that run's output: a second run
of this instrument in this tree answered byte for byte on runtime 10.0.15 with
.NET SDK 10.0.114. Nothing in the workspace builds the file and no gate runs
it. The rows are deterministic string-to-float answers on the runtime the
sample's first line names; a pin move or a runtime move is re-checked by
re-running the probe and re-reading the rows, not by a gate.

What the sample measures, in its own columns:

- **OM**, what the method the pin calls answers, equals the **FloatEnUS**
  column — `NumberStyles.Float` in en-US, the group separator off — on every
  row. That equality is the grammar `try_parse_single_omv` carries, and what
  the test's doc names when it says `NumberStyles.Float` alone in en-US.
- The other four candidates locate that equality: **FloatThEnUS** and
  **FloatThInv** take the group comma OM refuses, **FloatInv** takes the
  infinity words OM refuses and rejects the U+221E OM takes, and **IntInv**
  takes no decimal OM accepts. The recognizer is the Rust spelling of the
  FloatEnUS reading plus the `f32` narrowing the pin's `out float` takes.
- **INT** is the pin's `(int)timeSeconds` cast of the OM answer, and its
  undefined rows are the `NaN` and `±inf` cast [docs/found/Q726.md](../../docs/found/Q726.md)
  records as a divergence: the port drops a non-finite delay rather than cast
  it, the pin's `(int)NaN` being INT_MIN on the x86 CLR it ships.