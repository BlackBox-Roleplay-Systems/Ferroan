# Script-control oracle

`cargo`-free companion to Q846 (P4.11a), the viewer's script control. It records
the ground truth the Rust tests assert in
`crates/ferroan-scene/src/frame/tests/script_control.rs` and
`crates/ferroan-client/src/circuit_tests.rs`, so the answer element and the
three inbound datagrams are compared against the pinned C# libraries and not
against a Ferroan round trip or against literals the same author re-derived.

What it records, and where each piece comes from:

- **The answer element**, ten cases of `IEventQueue.ScriptRunningEvent`, the
  bytes a region enqueues when a viewer asks whether a prim's script is running:
  the three `ScriptCompileTarget` values a script can carry (`Unspecified`,
  `Luau`, `LslOnLuau`), the stopped state, one and two zero ids, and four cases
  carrying the `Engine` and `EngineChoice` pair 427–431 writes — a held script,
  a saved YEngine choice, no engine holding the script, and a Luau script with
  the pair beside its three target fields. Each line is tagged `engines=on` or
  `engines=off` for whether the call passed an engine at all, and `on` carries
  `engine=` and `choice=`. An empty name is recorded as `engine=` and not as a
  missing field, because `Scene.GetScriptEngineRunning`
  (`Scene.Inventory.cs` 321–331) and `GetScriptEngineChoice` (334–338) answer
  `string.Empty` and never null, so 429's `?? string.Empty` is unreachable from
  a real caller and no case records it. The
  calls are `EventQueueGetHandlers.cs` `StartEvent` 48–56,
  `ScriptRunningEvent` 409–435 — the compile-target arm at 417–426 and the
  engine arm at 427–431 — and `EndEventToBytes` 68–73, copied verbatim in
  `Program.cs` and cited there. The
  encoder is libopenmetaverse's `LLSDxmlEncode2`
  (`OpenMetaverse.StructuredData/LLSD/LLSDxmlEncode.cs` 40) and not this
  repository's `Source/OpenSim.Framework/LLSDxmlEncode.cs` 38, a class of the
  same shape named `LLSDxmlEncode` that takes a `StringBuilder`. The recorded
  element is the inner one: `EventQueueGetModule.GetEvents` batches what the
  queue holds under `EventHeader` = `<llsd><map><key>events</key><array>` (437),
  so the envelope is the cap's and not the element's.
- **The three inbound datagrams**, filled and encoded by the generated packet
  classes those packages carry (`OpenMetaverse.Packets.GetScriptRunningPacket`,
  `SetScriptRunningPacket`, `ScriptResetPacket`) over the layout
  `data/message_template.msg` gives them — copied here as
  `crates/ferroan-protocol/message_template.msg` at 5451–5460, 5475–5490 and
  5492–5505, the same classes `tools/reference-oracle/Packets.cs` 461 fills.
  Four lines carry two ids that **differ from each other**, so a reader that
  swaps `ObjectID` and `ItemID` differs on all four and on the element too. The
  shared reference capture cannot make that distinction: every `LLUUID` field in
  all 478 datagrams under `fixtures/oracle/packet/` carries the one fill value
  `00112233-4455-6677-8899-aabbccddeeff` (`tools/reference-oracle/Packets.cs`
  80, [docs/PROTOCOL.md](../../docs/PROTOCOL.md) 159), so a swap inside a
  capture is invisible there. One of the four carries `running=false`, the one
  state the shared capture does not carry: its `Running` byte is `00`, against
  the capture's `01`, and the two distinct `SetScriptRunning` lines differ in
  that byte alone. The capture itself is the `set-running-fill` line's equal,
  byte for byte, and not either distinct line's.
- **The three fill cases**, the same three messages under the shared fill value
  for every field, each tagged `equals=packet/<Message>.bin`. A Rust test
  requires each one to equal the committed capture byte for byte, which is what
  ties the distinct lines to the fixture set the rest of the protocol tests read
  and shows the two id pairs are the only difference between them.

The arithmetic-free parts — the uuid rendering, the LLSD XML and the datagram
bytes — come from the `UtopiaSkye.OpenMetaverse` 1.2.9 packages the pin's
`Directory.Build.props` 30–34 inject tree-wide. `Program.cs` refuses to run
against anything else: it checks the informational version of both assemblies
that produce bytes, `1.2.9+a3596616c1`, which carries the package version and
the libopenmetaverse commit it was built from, so a package move fails the run
instead of quietly re-recording. The three copied method bodies are
OpenSimulator contributors' under BSD-3-Clause and the file keeps that notice
beside its own `SPDX-License-Identifier: MIT` line, as
[docs/PORTING.md](../../docs/PORTING.md) requires of a file that copies source;
everything else in it is new Ferroan code under MIT.

OpenSim-NGC/OpenSim-Tranquillity @ `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
OpenSim-NGC/libopenmetaverse @ `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`.

## Regenerating

The oracle is not wired into `cargo xtask`; run it with the .NET SDK directly.
It needs no reference checkout, only the NuGet package.

```
dotnet run --project tools/script-control-oracle -- generate fixtures/script-control
dotnet run --project tools/script-control-oracle -- verify   fixtures/script-control
```

`generate` writes `fixtures/script-control/cases.txt` and its `digest.txt`;
`verify` rebuilds the document and requires the same bytes. The committed
fixture is what the Rust tests' expected values come from. It holds no
runtime-dependent line, so the same bytes come back on any machine with the
package; the run prints the assemblies and the runtime it used.